//! The GitHub forge (pull requests and issues as blocks, their live updates
//! through control) is a crate of its own, `arugulad-forge`
//! (crates/arugulad-forge, #232), which the binary registers ([`install`])
//! when its `forge` feature is on, as it is by default. Labs' GitLab and
//! Forgejo are built on it, so the binary's `labs` feature turns it on.
//!
//! **The surface:** what the rest of the daemon calls is below. Each asks
//! the registered [`Forges`] or, with none, does nothing or says
//! [`not_built`], so no caller needs to know whether it's there. A build
//! without it has no forge blocks (a saved one says so when it's opened), no
//! forge tools in MCP's list and no live updates, and control's `forge.*`
//! messages go unheard. Everything in `arugula-proto` stays, so the protocol
//! is the same.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use arugula_control_wire::forge::{ForgeSend, OpAnswer};
use arugula_proto::{BlockType, forge::ForgeState};
use futures_util::future::BoxFuture;
use serde_json::Value;

use crate::{
    block::{Block, BlockCtx, BlockKind, BlockKinds},
    control::Control,
    forge_wait::{PrRef, PrVerdict},
    review::Runner,
    server::App,
};

/// The forge crate, as the daemon calls it.
pub trait Forges: Send + Sync + 'static {
    /// Registers the forge block type.
    fn kinds(&self, kinds: &mut BlockKinds);
    /// At start: where the forge keeps hooks' secrets, control (for
    /// GitHub), and the URLs this daemon is reached at.
    fn start(&self, state_dir: PathBuf, control: Option<&Arc<Control>>, urls: Vec<String>);
    /// A forge block's config, made whole from a link, `OWNER/REPO#N`, or
    /// `N` in a clone.
    fn open_config<'a>(&'a self, c: &'a Value, state_dir: &'a Path) -> BoxFuture<'a, Result<Value, String>>;
    /// Whether `gh` has a login for `host` now.
    fn gh_signed_in<'a>(&'a self, runner: &'a Runner, host: &'a str) -> BoxFuture<'a, Result<(), String>>;
    /// A text control's socket sent that may be the forge's.
    fn heard(&self, text: &str);
    /// The `forge.watch` messages for control's socket.
    fn watch_messages(&self) -> Option<tokio::sync::watch::Receiver<Option<String>>>;
    /// Whether a forge block's item is on a GitHub repo linked to a project.
    fn linked<'a>(&'a self, st: &'a ForgeState) -> BoxFuture<'a, bool>;
    /// Control's `forge.send` op (M168).
    fn send<'a>(&'a self, app: &'a Arc<App>, s: ForgeSend) -> BoxFuture<'a, OpAnswer>;
    /// Each pull request read from GitHub now, with the person's `gh` login.
    fn pr_verdicts<'a>(&'a self, app: &'a Arc<App>, prs: &'a [PrRef]) -> BoxFuture<'a, Vec<PrRead>>;
    /// Rerun the failed jobs of a pull request's red workflow runs, with
    /// the person's own `gh` login (Arugula #1771): what was done, in a line.
    fn rerun_failed<'a>(&'a self, app: &'a Arc<App>, pr: &'a PrRef) -> BoxFuture<'a, Result<String, String>>;
}

/// What reading a pull request for `wait` came to.
pub enum PrRead {
    Verdict(Box<PrVerdict>),
    /// It isn't there, or the person can't see it: one answer for both.
    Gone,
    /// No login to read with: nothing to wait on.
    NoLogin(String),
    /// A read that failed this time; the wait asks again.
    Failed(String),
}

static FORGES: OnceLock<Box<dyn Forges>> = OnceLock::new();

/// Puts the forge in this daemon (once, before `main`).
pub fn install(f: Box<dyn Forges>) {
    if FORGES.set(f).is_err() {
        tracing::warn!("the forge was registered twice");
    }
}

fn forges() -> Option<&'static dyn Forges> {
    FORGES.get().map(|f| f.as_ref())
}

/// Whether this daemon has the forge.
pub fn built() -> bool {
    forges().is_some()
}

/// What a request that needs the forge, in a build without it, answers.
pub fn not_built(what: &str) -> String {
    format!("{what} isn't in this build (built without the forge feature)")
}

/// A kind this build doesn't have: it says so ([`not_built`]).
struct NotBuilt(&'static str);

impl BlockKind for NotBuilt {
    fn create(&self, _ctx: BlockCtx, _config: Value) -> Result<Arc<dyn Block>, String> {
        Err(not_built(self.0))
    }
}

/// Registers the forge block type.
pub fn kinds(kinds: &mut BlockKinds) {
    match forges() {
        Some(f) => f.kinds(kinds),
        None => kinds.add(BlockType::Forge, NotBuilt("A forge block")),
    }
}

/// At start: where the forge keeps hooks' secrets, control (for GitHub), and
/// the URLs this daemon is reached at.
pub fn start(state_dir: PathBuf, control: Option<&Arc<Control>>, urls: Vec<String>) {
    if let Some(f) = forges() {
        f.start(state_dir, control, urls);
    }
}

/// A forge block's config, made whole from a link, `OWNER/REPO#N`, or `N` in
/// a clone.
pub async fn open_config(c: &Value, state_dir: &Path) -> Result<Value, String> {
    match forges() {
        Some(f) => f.open_config(c, state_dir).await,
        None => Err(not_built("A forge block")),
    }
}

/// Whether `gh` has a login for `host` now (asked afresh, not a block's
/// cached answer), for MCP's `capabilities` (#229). `Err`: why not.
pub async fn gh_signed_in(runner: &Runner, host: &str) -> Result<(), String> {
    match forges() {
        Some(f) => f.gh_signed_in(runner, host).await,
        None => Err(not_built("GitHub")),
    }
}

/// Each pull request as GitHub says now (`wait` with `pr`), not as a
/// block or the platform's mirror last had it.
pub async fn pr_verdicts(app: &Arc<App>, prs: &[PrRef]) -> Vec<PrRead> {
    match forges() {
        Some(f) => f.pr_verdicts(app, prs).await,
        None => prs.iter().map(|_| PrRead::NoLogin(not_built("GitHub"))).collect(),
    }
}

/// [`Forges::rerun_failed`].
pub async fn rerun_failed(app: &Arc<App>, pr: &PrRef) -> Result<String, String> {
    match forges() {
        Some(f) => f.rerun_failed(app, pr).await,
        None => Err(not_built("GitHub")),
    }
}

/// A text control's socket sent that may be the forge's (a poke or a
/// heartbeat).
pub fn from_control(text: &str) {
    if let Some(f) = forges() {
        f.heard(text);
    }
}

/// The `forge.watch` messages for control's socket.
pub fn watch_messages() -> Option<tokio::sync::watch::Receiver<Option<String>>> {
    forges()?.watch_messages()
}

/// Whether a forge block's item is on a GitHub repo linked to a project
/// for this machine's owner (M170's word on it, kept a few minutes): MCP's
/// `read_forge` reads it from the platform too then (M169).
pub async fn linked(st: &ForgeState) -> bool {
    match forges() {
        Some(f) => f.linked(st).await,
        None => false,
    }
}

/// `{"t": "ops"}` for control's socket (M168): the typed ops this machine
/// does when control asks: the run ops (M211), the hosted ones (Arugula
/// #209), the agents' (#394), the projects' (Arugula #992), and the
/// forge's when it's built; and the calls' (Arugula #1922) while this
/// machine transcribes them. Sent on connecting and again whenever the list
/// changes (Arugula #2025): at once when a flag is set here or control's
/// flags arrive ([`flags_changed`]); within [`OPS_EVERY`] when the flags'
/// files change otherwise (`arugulad flags` writes the file itself); and
/// within [`UV_EVERY`] when `uv` comes or goes. Control takes the latest
/// list as the machine's.
pub fn ops_message(state_dir: &std::path::Path) -> tokio::sync::watch::Receiver<Option<String>> {
    let (tx, rx) = tokio::sync::watch::channel(ops_text(state_dir));
    let dir = state_dir.to_owned();
    crate::task::spawn(async move {
        let mut stamp = flags_stamp(&dir);
        let mut read_at = std::time::Instant::now();
        loop {
            let flags = FLAGS_CHANGED.notified();
            let told = tokio::select! {
                () = tx.closed() => return,
                () = flags => true,
                () = tokio::time::sleep(OPS_EVERY) => false,
            };
            // A tick reads the list again only if a flags file changed or
            // `uv` is due a look: otherwise it costs two stats.
            let now_stamp = flags_stamp(&dir);
            if !told && now_stamp == stamp && read_at.elapsed() < UV_EVERY {
                continue;
            }
            (stamp, read_at) = (now_stamp, std::time::Instant::now());
            let now = ops_text(&dir);
            tx.send_if_modified(|was| {
                let changed = *was != now;
                *was = now;
                changed
            });
        }
    });
    rx
}

/// How often the flags' files are looked at when nothing said they changed.
const OPS_EVERY: std::time::Duration = std::time::Duration::from_secs(2);

/// How often the ops list is read again regardless, for `uv` coming or
/// going.
const UV_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// When the flags' files were last written, as far as a stat says.
fn flags_stamp(dir: &std::path::Path) -> [Option<std::time::SystemTime>; 2] {
    use arugula_proto::flags::{CONTROL_FILE, FILE};
    [FILE, CONTROL_FILE].map(|f| std::fs::metadata(dir.join(f)).and_then(|m| m.modified()).ok())
}

static FLAGS_CHANGED: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// A Labs flag may have changed here: control hears the ops list again if
/// it did ([`ops_message`]).
pub fn flags_changed() {
    FLAGS_CHANGED.notify_waiters();
}

fn ops_text(state_dir: &std::path::Path) -> Option<String> {
    let mut ops = arugula_control_wire::forge::Ops {
        ops: if built() {
            arugula_control_wire::forge::Ops::ours().ops
        } else {
            arugula_control_wire::forge::RUN_OPS
                .iter()
                .chain(arugula_control_wire::forge::HOSTED_OPS)
                .chain(arugula_control_wire::forge::AGENT_OPS)
                .chain(arugula_control_wire::forge::PROJECT_OPS)
                .chain(arugula_control_wire::forge::DOC_OPS)
                .chain(arugula_control_wire::forge::SESSION_OPS)
                .map(|s| (*s).to_owned())
                .collect()
        },
        ..Default::default()
    };
    if crate::calls::can(state_dir) {
        ops.ops.extend(arugula_control_wire::forge::CALL_OPS.iter().map(|s| (*s).to_owned()));
    }
    if crate::calls::can_talk(state_dir) {
        ops.ops.extend(arugula_control_wire::forge::TALK_OPS.iter().map(|s| (*s).to_owned()));
    }
    if crate::guided_clips::can() {
        ops.ops.extend(arugula_control_wire::forge::GUIDED_OPS.iter().map(|s| (*s).to_owned()));
    }
    serde_json::to_string(&ops).ok()
}

/// `docs.list` (Arugula #1023): the library's Docs, read off the runtime.
/// `unknown` in a build without Docs.
async fn library_docs(state: std::path::PathBuf) -> OpAnswer {
    match crate::task::spawn_blocking(move || crate::features::library_docs(&state)).await {
        Ok(Some(docs)) => OpAnswer::Docs { docs },
        Ok(None) => OpAnswer::Unknown,
        Err(e) => OpAnswer::Failed { error: e.to_string() },
    }
}

/// A text control's socket sent, if it asks an op of this machine (M168):
/// whether it was one. The op runs on its own, and its answer goes to
/// `answers`.
pub fn op_from_control(app: &Arc<App>, text: &str, answers: &tokio::sync::mpsc::UnboundedSender<String>) -> bool {
    use arugula_control_wire::forge::{DaemonOp, OpAsk, OpDone};
    let Ok(ask) = serde_json::from_str::<OpAsk>(text) else { return false };
    let (app, answers) = (app.clone(), answers.clone());
    crate::task::spawn(async move {
        let answer = match ask.op {
            DaemonOp::ForgeSend(s) => match forges() {
                Some(f) => f.send(&app, s).await,
                None => OpAnswer::Unknown,
            },
            DaemonOp::RunStart(s) => crate::hosted::runs::start(&app, &s),
            DaemonOp::RunRevoke(r) => crate::hosted::runs::revoke(&app, &r),
            DaemonOp::HostedArchive(_) => crate::hosted::archive::flush(None).await,
            DaemonOp::HostedArchiveBlocks(b) => crate::hosted::archive::flush(Some(&b.blocks)).await,
            DaemonOp::AgentMention(m) => crate::agent_mentions::deliver(app.as_ref(), &m).await,
            DaemonOp::MachineAgents(a) => crate::agent_mentions::sessions_for(app.as_ref(), &a).await,
            DaemonOp::AgentGrantAsk(a) => crate::agent_mentions::grant_ask(app.as_ref(), &a).await,
            DaemonOp::RepoMoved(m) => crate::session_project::repo_moved(&app.mux, &app.control, &m.repo).await,
            DaemonOp::MentionsHeld(a) => crate::agent_mentions::held(app.as_ref(), &a),
            DaemonOp::DocsList(_) => library_docs(app.control.state_dir().to_owned()).await,
            DaemonOp::SessionCard(c) => crate::session_card::set(app.as_ref(), &c).await,
            DaemonOp::SessionProject(p) => crate::session_project::set(&app.mux, &app.control, &p).await,
            DaemonOp::AskApproved(a) => crate::approvals::approved(&app, &a).await,
            DaemonOp::Checkouts(c) => crate::approvals::checkouts(&app, &c).await,
            DaemonOp::CallTranscribe(a) => crate::calls::transcribe(&app, a).await,
            DaemonOp::CallStop(a) => crate::calls::stop(&a),
            DaemonOp::CallTalk(a) => crate::calls::talk(&app, a).await,
            DaemonOp::CallQuiet(a) => crate::calls::quiet(&a),
            DaemonOp::CallVoice(a) => crate::calls::voice(&a),
            DaemonOp::GuidedRecord(a) => crate::guided_clips::record(&app.control, a),
        };
        let _ = answers.send(serde_json::to_string(&OpDone::new(ask.id, answer)).unwrap_or_default());
    });
    true
}
