//! M255: `arugulad --hosted` runs agent sessions (thread = session,
//! Arugula #129). Against a fake control that enrolls the box and lists its
//! workspace's sessions on every pull, as the platform does, with
//! `fake_acp.py` as the session's Claude Code, and a stand-in for sudo
//! (`ARUGULA_HOSTED_SUDO`) that runs as the test's user what the box runs
//! as a session user, and says so:
//! - a session's first prompt runs as its slot's user, in a clone of the
//!   workspace's repo on the session's branch, with the repo's CLAUDE.md as
//!   text, and its reports are signed by the box, numbered from 1;
//! - that branch starts from the repo's default branch as GitHub has it
//!   when the session starts, or from the clone, said, when GitHub can't
//!   be read (Arugula #263);
//! - a follow-up queued mid-turn waits for the turn, then runs, credited to
//!   its own author; a cancel stops the turn;
//! - a question and a permission go out as `needs_input`, and the answers
//!   people give come back to the agent;
//! - a daemon restart, between turns or mid-turn, neither loses nor doubles
//!   a prompt, and the agent's conversation goes on;
//! - with three sessions on the box a fourth waits, until one is stopped;
//! - the workspace's finish step (M261) runs after each turn as the
//!   session's user: passing, the turn is pushed and the session done;
//!   failing, the agent gets one fix turn with its output, pushed if it
//!   passes then, and failing again it's done, unpushed;
//! - a session that ends leaves its slot clean: what its pushes left, its
//!   checkout and its user's `~/.claude` go.
//! - a turn that commits pushes the session's branch, and only it, with a
//!   token control mints for that push and the box revokes after (M259); a
//!   turn with nothing new pushes nothing.
//! - a Try 3's three sessions (M264) run at once, each in a slot of its
//!   own, on the harness asked for, and a review waits for a slot, then
//!   runs read-only: no finish step, no push, and its reply reported.
//! - before a rebuild (Arugula #209), control's `hosted.archive` over the
//!   relay sends each open agent block's transcript, a session's too, and
//!   the blocks stay open.
//! - a done session control says to park (Arugula #215) has its transcript
//!   archived, then its block closed, keeping its checkout and
//!   `~/.claude`; a reply opens a block again on the same user and
//!   checkout, resuming its conversation; with three running, a parked
//!   one's reply waits until one parks.
//! - a session in a repo linked to the project that the box's setup didn't
//!   clone (Fleet 6) clones it from GitHub, shallow, with a token control
//!   mints for that clone and the box revokes after, then pushes from it.
//! - a session runs only under the project's standing grant (aru-115, as
//!   amended), checked against what the box pinned, before it's taken and
//!   before each turn: with none, or one that doesn't check out, it fails
//!   saying why and its agent never starts; a revoke saying `running stop`
//!   ends a session mid-turn, one saying `finish` once its turn ends, and
//!   new sessions and follow-ups are refused after either; a session whose
//!   grant only goes away (none listed, no revoke) finishes its turn and
//!   stays, until a follow-up needs one. The same with a grant and a revoke
//!   signed by a passkey, as production's are. Whatever queues a turn, a
//!   mention say, it's checked as it goes to the agent; what a restart saved
//!   waits for a pull; a stop doesn't wait on control, and it stops a push; a
//!   grant older than one the box has seen is refused; and with control out
//!   of reach, a grant the box can't check yet waits rather than failing.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use arugula_control_wire::{
    hosted::{EnrollRequest, Enrollment},
    work::{
        AgentSessionWork, FinishResult, FinishStep, SessionAction, SessionDetail, SessionPrompt, SessionReport, Work,
    },
};
use arugula_e2e::{
    Cert, DeviceKeys, Kind, Trust,
    hosted::{Delegation, HostedCert, HostedKey},
    project_grant::{GrantRevoke, ProjectGrant, Running},
    session::{Event, Kind as EvKind, State},
};
use arugula_testkit::arugulad;
use axum::{
    Json, Router,
    extract::{State as Axum, ws::WebSocketUpgrade},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};

const PROJECT: &str = "prj_1";
const WORKSPACE: &str = "hw_1";

/// A session as the platform has it.
#[derive(Clone)]
struct Ses {
    work: AgentSessionWork,
    /// Stopped by a person: no longer listed, and its reports refused.
    stopped: bool,
}

/// A standing grant under `d` by `acct1`, good for a day from now, as
/// `change` leaves it, confirmed by `by`'s passkey `pk` (DK6: a box takes
/// no device's signature, Arugula #2308).
fn signed_grant(d: &Delegation, by: &DeviceKeys, change: impl FnOnce(&mut ProjectGrant)) -> ProjectGrant {
    let now = arugula_e2e::now_ms();
    let mut g = ProjectGrant::v2(d, "acct1", now, now + 86_400_000);
    change(&mut g);
    g.passkey = Some(passkey_over(by, "pk", &g.passkey_challenge(), "https://c.test"));
    g
}

/// A revoke of the project's grants under `d` by `acct1`, made `at`,
/// confirmed by `by`'s passkey `pk`.
fn passkey_revoke(d: &Delegation, running: Running, at: u64, by: &DeviceKeys) -> GrantRevoke {
    let mut r = GrantRevoke::v3(PROJECT, &d.id(), running, at, "acct1");
    r.passkey = Some(passkey_over(by, "pk", &r.passkey_challenge(), "https://c.test"));
    r
}

/// `by`'s passkey `id` over `challenge`, from `origin`, as
/// `navigator.credentials.get` gives it.
fn passkey_over(by: &DeviceKeys, id: &str, challenge: &str, origin: &str) -> arugula_e2e::passkey::Assertion {
    use base64::Engine as _;
    use sha2::{Digest as _, Sha256};
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let cd = json!({ "type": "webauthn.get", "challenge": challenge, "origin": origin }).to_string();
    let mut data = Sha256::digest(b"c.test").to_vec();
    data.extend_from_slice(&[0x05, 0, 0, 0, 0]);
    let mut signed = data.clone();
    signed.extend_from_slice(&Sha256::digest(cd.as_bytes()));
    arugula_e2e::passkey::Assertion {
        id: id.into(),
        client_data_json: b64.encode(cd.as_bytes()),
        authenticator_data: b64.encode(&data),
        signature: b64.encode(by.signature(&signed)),
    }
}

#[derive(Clone)]
struct Fake {
    url: Arc<Mutex<String>>,
    root: Arc<DeviceKeys>,
    root_cert: Cert,
    key: Arc<HostedKey>,
    delegation: Delegation,
    enrolled: Arc<Mutex<Option<(Enrollment, String)>>>,
    sessions: Arc<Mutex<BTreeMap<String, Ses>>>,
    /// Every report taken, in order.
    reports: Arc<Mutex<Vec<SessionReport>>>,
    /// Reports refused, and why.
    refused: Arc<Mutex<Vec<String>>>,
    pulls: Arc<Mutex<u32>>,
    /// Every turn the box asked M185's gate for, as it asked.
    asked: Arc<Mutex<Vec<Value>>>,
    /// Every push token the box asked for (M259), and those it revoked.
    pushes: Arc<Mutex<Vec<Value>>>,
    /// Every call a session's agent made on its project's issues, as the
    /// box sent it to control.
    issue_asks: Arc<Mutex<Vec<Value>>>,
    /// What the session's agent asked of its watches (Arugula #1035).
    watch_asks: Arc<Mutex<Vec<Value>>>,
    revoked: Arc<Mutex<Vec<String>>>,
    /// The relay socket, to ask the box an op on (Arugula #209), and what
    /// the box said on it.
    relay: Arc<Mutex<Option<tokio::sync::mpsc::UnboundedSender<String>>>>,
    said: Arc<Mutex<Vec<Value>>>,
    /// The transcripts the box archived (M184).
    transcripts: Arc<Mutex<Vec<Value>>>,
    /// What the box said it takes on its last pull.
    takes: Arc<Mutex<String>>,
    /// The project's standing grant, listed with every session, as the
    /// platform lists its live one. A good one, unless a test changes it.
    grant: Arc<Mutex<Option<ProjectGrant>>>,
    /// The project's revokes, on every pull.
    revokes: Arc<Mutex<Vec<GrantRevoke>>>,
    /// What a pull carries of the grant's signer's passkey log.
    carried: Arc<Mutex<Option<arugula_e2e::passkey::Log>>>,
    /// Control doesn't answer a pull, or a report, until this is cleared.
    stalled: Arc<std::sync::atomic::AtomicBool>,
    /// A pull is answered with an error.
    pull_down: Arc<std::sync::atomic::AtomicBool>,
    /// A refresh (the box's project, its passkey logs) is answered with an
    /// error.
    trust_down: Arc<std::sync::atomic::AtomicBool>,
}

impl Fake {
    fn new() -> Self {
        let root = DeviceKeys::generate();
        let mut root_cert = Cert::new(&root, "acct1", Kind::Browser, "laptop");
        root_cert.sign_with(&root);
        let key = HostedKey::generate();
        let mut delegation = Delegation {
            project: PROJECT.into(),
            owner: "account:acct1".into(),
            key: key.public(),
            at: 1,
            by: String::new(),
            sig: String::new(),
        };
        delegation.sign_with(&root);
        let grant = Some(signed_grant(&delegation, &root, |_| {}));
        Fake {
            grant: Arc::new(Mutex::new(grant)),
            revokes: Default::default(),
            carried: Default::default(),
            stalled: Default::default(),
            pull_down: Default::default(),
            trust_down: Default::default(),
            url: Default::default(),
            root: Arc::new(root),
            root_cert,
            key: Arc::new(key),
            delegation,
            enrolled: Default::default(),
            sessions: Default::default(),
            reports: Default::default(),
            refused: Default::default(),
            pulls: Default::default(),
            asked: Default::default(),
            pushes: Default::default(),
            issue_asks: Default::default(),
            watch_asks: Default::default(),
            revoked: Default::default(),
            relay: Default::default(),
            said: Default::default(),
            transcripts: Default::default(),
            takes: Default::default(),
        }
    }

    /// While control is stalled ([`Fake::stalled`]), wait.
    async fn hold(&self) {
        while self.stalled.load(std::sync::atomic::Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// acct1's passkey log: `pk`, the root's key, and then each of `more`.
    fn log_with(&self, more: &[(&str, &DeviceKeys)]) -> arugula_e2e::passkey::Log {
        let added = |id: &str, by: &DeviceKeys, at: u64| arugula_e2e::passkey::Draft {
            account: "acct1".into(),
            event: arugula_e2e::passkey::Change::Added,
            credential: id.into(),
            rp: "c.test".into(),
            alg: arugula_e2e::passkey::EDDSA,
            key: by.sign_public().to_vec(),
            aaguid: arugula_e2e::passkey::NO_AAGUID.into(),
            at,
            by: "signup".into(),
        };
        let mut events = vec![added("pk", &self.root, 1).after(None)];
        for (i, (id, by)) in more.iter().enumerate() {
            let next = added(id, by, 2 + i as u64).after(events.last());
            events.push(next);
        }
        arugula_e2e::passkey::Log { account: "acct1".into(), events, began: None }
    }

    fn passkey_log(&self) -> arugula_e2e::passkey::Log {
        self.log_with(&[])
    }

    /// A v2 grant by `account`, good for a day, confirmed by `by`'s passkey
    /// `id`, from the origin the box pinned.
    fn passkey_grant(&self, account: &str, by: &DeviceKeys, id: &str) -> ProjectGrant {
        let now = arugula_e2e::now_ms();
        let mut g = ProjectGrant::v2(&self.delegation, account, now, now + 86_400_000);
        g.passkey = Some(passkey_over(by, id, &g.passkey_challenge(), "https://c.test"));
        g
    }

    /// Say `op` over the relay.
    fn relay(&self, op: Value) {
        self.relay.lock().unwrap().as_ref().expect("the relay socket").send(op.to_string()).unwrap();
    }

    fn device(&self) -> String {
        self.enrolled.lock().unwrap().as_ref().map(|(e, _)| e.cert.device.clone()).unwrap_or_default()
    }

    /// A new session, queued with its first prompt.
    fn start(&self, id: &str, slug: &str, prompt: SessionPrompt) {
        self.start_with(id, slug, prompt, None);
    }

    /// [`Fake::start`], on a workspace whose spec has a finish step.
    fn start_with(&self, id: &str, slug: &str, prompt: SessionPrompt, finish: Option<FinishStep>) {
        self.start_as(id, slug, prompt, finish, None, false);
    }

    /// [`Fake::start_with`], on `harness`, or a review (M264).
    fn start_as(
        &self,
        id: &str,
        slug: &str,
        prompt: SessionPrompt,
        finish: Option<FinishStep>,
        harness: Option<&str>,
        review: bool,
    ) {
        self.start_on(id, slug, prompt, finish, harness, review, None);
    }

    /// [`Fake::start_as`], on `model` (Arugula #215).
    #[allow(clippy::too_many_arguments)]
    fn start_on(
        &self,
        id: &str,
        slug: &str,
        prompt: SessionPrompt,
        finish: Option<FinishStep>,
        harness: Option<&str>,
        review: bool,
        model: Option<&str>,
    ) {
        self.start_in(id, slug, prompt, finish, harness, review, model, "acme/app");
    }

    /// [`Fake::start_on`], in `repo`.
    #[allow(clippy::too_many_arguments)]
    fn start_in(
        &self,
        id: &str,
        slug: &str,
        prompt: SessionPrompt,
        finish: Option<FinishStep>,
        harness: Option<&str>,
        review: bool,
        model: Option<&str>,
        repo: &str,
    ) {
        let work = AgentSessionWork {
            session: id.into(),
            project: PROJECT.into(),
            workspace: WORKSPACE.into(),
            asker: prompt.author.clone(),
            repo: Some(repo.into()),
            branch: format!("arugula/{}-{slug}", &id[4..12]),
            state: "queued".into(),
            n: 0,
            prompts: vec![prompt],
            actions: vec![],
            finish,
            harness: harness.map(str::to_owned),
            review,
            model: model.map(str::to_owned),
            park: false,
            grant: None,
            passkey_log: None,
        };
        self.sessions.lock().unwrap().insert(id.into(), Ses { work, stopped: false });
    }

    fn queue(&self, id: &str, p: SessionPrompt) {
        self.sessions.lock().unwrap().get_mut(id).unwrap().work.prompts.push(p);
    }

    fn ask(&self, id: &str, a: SessionAction) {
        self.sessions.lock().unwrap().get_mut(id).unwrap().work.actions.push(a);
    }

    /// Control's word that `id` is parked, or not (Arugula #215).
    fn park(&self, id: &str, on: bool) {
        self.sessions.lock().unwrap().get_mut(id).unwrap().work.park = on;
    }

    fn stop(&self, id: &str) {
        self.sessions.lock().unwrap().get_mut(id).unwrap().stopped = true;
    }

    fn state(&self, id: &str) -> String {
        self.sessions.lock().unwrap()[id].work.state.clone()
    }

    /// Session `id`'s reports, each checked against the box's key.
    fn of(&self, id: &str) -> Vec<(SessionReport, SessionDetail)> {
        let sign = self.enrolled.lock().unwrap().as_ref().unwrap().1.clone();
        let device = self.device();
        let out: Vec<SessionReport> =
            self.reports.lock().unwrap().iter().filter(|r| r.session == id).cloned().collect();
        out.into_iter()
            .map(|r| {
                let ev = Event {
                    session: &r.session,
                    n: r.n,
                    kind: EvKind::parse(&r.kind).unwrap(),
                    from: State::parse(&r.from).unwrap(),
                    to: State::parse(&r.to).unwrap(),
                    at: r.at,
                    detail: &r.detail,
                    daemon: &device,
                };
                assert!(ev.verify(&sign, &r.sig), "{r:?} isn't signed by the box");
                let d = serde_json::from_str(&r.detail).unwrap();
                (r, d)
            })
            .collect()
    }

    /// Session `id`'s moves and turns (no heartbeats or errors), as
    /// `(kind, from, to)`.
    fn moves(&self, id: &str) -> Vec<(String, String, String)> {
        self.of(id)
            .into_iter()
            .filter(|(r, _)| r.kind == "state" || r.kind == "turn")
            .map(|(r, _)| (r.kind, r.from, r.to))
            .collect()
    }

    /// The prompts each turn of session `id` started with, in order.
    fn turns(&self, id: &str) -> Vec<Vec<String>> {
        self.of(id)
            .into_iter()
            .filter(|(r, d)| r.kind == "state" && r.to == "working" && !d.prompts.is_empty())
            .map(|(_, d)| d.prompts)
            .collect()
    }

    fn pulls(&self) -> u32 {
        *self.pulls.lock().unwrap()
    }

    /// Session `id`'s turn reports' details, in order.
    fn turn_reports(&self, id: &str) -> Vec<SessionDetail> {
        self.of(id).into_iter().filter(|(r, _)| r.kind == "turn").map(|(_, d)| d).collect()
    }
}

async fn about(Axum(f): Axum<Fake>) -> Json<Value> {
    let url = f.url.lock().unwrap().clone();
    Json(json!({ "control": true, "daemon_auth": 2, "url": url }))
}

async fn enroll(Axum(f): Axum<Fake>, Json(b): Json<EnrollRequest>) -> Response {
    let mut cert = HostedCert::new(&f.delegation, WORKSPACE, "box", &b.noise, &b.sign, arugula_e2e::now_ms());
    f.key.sign(&mut cert);
    let e = Enrollment {
        url: f.url.lock().unwrap().clone(),
        cert,
        delegation: f.delegation.clone(),
        revocations: vec![],
        closed: vec![],
        team: None,
        roster: None,
        certs: Default::default(),
        trust: Some(Trust { account: "acct1".into(), root: f.root.id() }),
        account_certs: vec![f.root_cert.clone()],
        account_revocations: vec![],
        locked: false,
        lock: None,
        legacy_app_children: None,
        // acct1's passkey (the root's key, as an Ed25519 passkey), and the
        // origin it's used from.
        passkey_logs: Some([("acct1".to_owned(), f.passkey_log())].into()),
        passkey_origins: Some(arugula_e2e::passkey::origins_of_sites(["https://c.test"])),
        purpose: None,
    };
    *f.enrolled.lock().unwrap() = Some((e.clone(), b.sign));
    Json(e).into_response()
}

async fn trust(Axum(f): Axum<Fake>) -> Response {
    if f.trust_down.load(std::sync::atomic::Ordering::SeqCst) {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    match f.enrolled.lock().unwrap().clone() {
        Some((e, _)) => Json(e).into_response(),
        None => StatusCode::UNAUTHORIZED.into_response(),
    }
}

/// The relay socket: what the box says on it is kept, and what's sent to
/// [`Fake::relay`] goes to it.
async fn dial(Axum(f): Axum<Fake>, up: WebSocketUpgrade) -> Response {
    up.on_upgrade(|ws| async move {
        use axum::extract::ws::Message;
        use futures_util::{SinkExt as _, StreamExt as _};
        let (mut tx, mut rx) = ws.split();
        let (asks, mut asked) = tokio::sync::mpsc::unbounded_channel::<String>();
        *f.relay.lock().unwrap() = Some(asks);
        loop {
            tokio::select! {
                m = rx.next() => match m {
                    Some(Ok(Message::Text(t))) => {
                        if let Ok(v) = serde_json::from_str::<Value>(t.as_str()) {
                            f.said.lock().unwrap().push(v);
                        }
                    }
                    Some(Ok(_)) => {}
                    _ => break,
                },
                Some(a) = asked.recv() => {
                    if tx.send(Message::Text(a.into())).await.is_err() {
                        break;
                    }
                }
            }
        }
    })
}

/// A transcript the box archived (M184), kept as the platform would.
async fn archived(Axum(f): Axum<Fake>, Json(b): Json<Value>) -> Json<Value> {
    let mut all = f.transcripts.lock().unwrap();
    all.push(b);
    Json(json!({ "id": format!("htx_{}", all.len()) }))
}

/// Every session that hasn't ended, as the platform lists them (the box
/// keeps to its own cap).
async fn work(Axum(f): Axum<Fake>, q: axum::extract::Query<BTreeMap<String, String>>) -> Response {
    *f.pulls.lock().unwrap() += 1;
    *f.takes.lock().unwrap() = q.get("takes").cloned().unwrap_or_default();
    f.hold().await;
    if f.pull_down.load(std::sync::atomic::Ordering::SeqCst) {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let grant = f.grant.lock().unwrap().clone();
    let carried = f.carried.lock().unwrap().clone();
    let sessions = f
        .sessions
        .lock()
        .unwrap()
        .values()
        .filter(|s| !s.stopped)
        .map(|s| AgentSessionWork { grant: grant.clone(), passkey_log: carried.clone(), ..s.work.clone() })
        .collect();
    Json(Work { items: vec![], revokes: f.revokes.lock().unwrap().clone(), sessions }).into_response()
}

/// As the platform takes a report: the next number only, a move the box
/// may make, then its prompts and actions are taken off the lists.
async fn report(Axum(f): Axum<Fake>, Json(r): Json<SessionReport>) -> Json<Value> {
    f.hold().await;
    let mut all = f.sessions.lock().unwrap();
    let Some(s) = all.get_mut(&r.session) else { return Json(json!({ "kind": "refused", "why": "no such session" })) };
    let refuse = |why: String, now: Option<&str>, next: Option<u64>| {
        f.refused.lock().unwrap().push(format!("{} n {}: {why}", r.session, r.n));
        Json(json!({ "kind": "refused", "why": why, "now": now, "next": next }))
    };
    if s.stopped {
        return refuse("stopped".into(), Some("stopped"), None);
    }
    // As the platform does: one it took before, signed the same, is a retry
    // whose answer was lost (Arugula #1120: a box stopped between control
    // taking a report and keeping that it had).
    if r.n <= s.work.n
        && f.reports.lock().unwrap().iter().any(|k| k.session == r.session && k.n == r.n && k.sig == r.sig)
    {
        return Json(json!({ "kind": "already" }));
    }
    if r.n != s.work.n + 1 {
        return refuse(format!("n {} isn't {}", r.n, s.work.n + 1), None, Some(s.work.n + 1));
    }
    if r.from != s.work.state {
        return refuse(format!("from {} but it's {}", r.from, s.work.state), None, None);
    }
    let d: SessionDetail = serde_json::from_str(&r.detail).unwrap();
    let starts = r.kind == "state" && r.to == "working" && (r.from == "queued" || r.from == "done");
    if starts && d.prompts.is_empty() && !(d.in_block && r.from == "done") {
        return refuse("a turn starts with the queued prompts it names".into(), None, None);
    }
    s.work.n = r.n;
    s.work.state = r.to.clone();
    s.work.prompts.retain(|p| !d.prompts.contains(&p.id));
    s.work.actions.retain(|a| !d.actions.contains(&a.id));
    f.reports.lock().unwrap().push(r);
    Json(json!({ "kind": "taken" }))
}

/// M185's gate: every turn may run.
async fn turn(Axum(f): Axum<Fake>, Json(b): Json<Value>) -> Json<Value> {
    f.asked.lock().unwrap().push(b);
    Json(json!({ "turn": "trn_1", "pays": "project", "auth": "key" }))
}

/// The push token for a session's branch, as the platform mints it (M259).
async fn push_token(Axum(f): Axum<Fake>, Json(b): Json<Value>) -> Json<Value> {
    f.pushes.lock().unwrap().push(b);
    let revoke = format!("{}/installation/token", f.url.lock().unwrap());
    Json(json!({ "kind": "given", "token": PUSH_TOKEN, "expires_at": "2099-01-01T00:00:00Z", "revoke": revoke }))
}

async fn revoke(Axum(f): Axum<Fake>, h: axum::http::HeaderMap) -> StatusCode {
    let bearer = h.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
    f.revoked.lock().unwrap().push(bearer);
    StatusCode::NO_CONTENT
}

const PUSH_TOKEN: &str = "ghs_m259_push_token_for_the_test";

async fn turn_end() -> Json<Value> {
    Json(json!({ "ended": true }))
}

/// A session's agent reading and commenting on its project's issues
/// (aru-115, amended): what it was asked is kept, and answered as the
/// platform would.
/// `/api/hosted/work/session/watch`: a watch made live, or a list of one.
async fn watches(Axum(f): Axum<Fake>, Json(b): Json<Value>) -> Json<Value> {
    f.watch_asks.lock().unwrap().push(b.clone());
    Json(match b["op"].as_str() {
        Some("create") => json!({ "kind": "made", "made": { "id": "wch_0000000000000001", "state": "live",
            "expires_ms": 9_999_999_999_999u64 } }),
        Some("list") => json!({ "kind": "list", "list": { "watches": [{ "id": "wch_0000000000000001",
            "session": b["session"], "targets": ["acme/app#7 until ready"], "state": "live", "created_ms": 1,
            "expires_ms": 2 }] } }),
        _ => json!({ "kind": "refused", "why": "no such watch" }),
    })
}

async fn issues(Axum(f): Axum<Fake>, Json(b): Json<Value>) -> Json<Value> {
    f.issue_asks.lock().unwrap().push(b.clone());
    Json(match b["op"].as_str() {
        Some("list") => json!({ "kind": "list", "list": { "project": PROJECT, "issues": [], "more": false } }),
        Some("comment") => json!({ "kind": "commented", "seq": 7 }),
        Some("thread_file") => json!({ "kind": "refused", "why": "a file goes to session/file" }),
        Some("thread_post") => json!({ "kind": "posted", "room": b["room"], "seq": 12 }),
        Some("create") => json!({
            "kind": "created",
            "issue": {
                "id": "iss_00000000000000000000000000000004", "project": PROJECT, "number": 4,
                "title": b["title"], "body": b["body"], "state": "open", "close_reason": null, "author": "",
                "agent": { "machine": b["session"], "machine_name": "Agent session" }, "labels": b["labels"],
                "assignees": [], "github": null, "created_at": 1, "updated_at": 1, "closed_at": null,
            },
            "url": "https://app.example/issues/iss_00000000000000000000000000000004",
        }),
        Some("doc_create" | "doc_write" | "doc_read") if !b["id"].is_null() || b["op"] == "doc_create" => {
            let sections: Vec<Value> = match b["op"].as_str() {
                Some("doc_create") => b["doc"]["sections"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        json!({ "id": format!("s{}", i + 1), "heading": s["heading"], "intent": s["intent"], "body": s["markdown"], "rev": 0 })
                    })
                    .collect(),
                _ => vec![json!({ "id": "s1", "heading": "Said", "intent": "", "body": "filled", "rev": 1 })],
            };
            let title = b["doc"]["title"].as_str().unwrap_or("From the thread");
            json!({
                "kind": "doc",
                "view": {
                    "doc": {
                        "id": DOC, "project": PROJECT, "title": title, "author": "",
                        "agent": { "machine": b["session"], "machine_name": "Agent session" },
                        "sections": sections.len(), "written": 1, "rev": 1, "created_at": 1, "updated_at": 1,
                    },
                    "sections": sections,
                    "writer": true,
                },
                "url": format!("https://app.example/p/{PROJECT}/docs/{DOC}"),
            })
        }
        Some("doc_read") => json!({ "kind": "docs", "list": { "project": PROJECT, "docs": [], "writer": true } }),
        _ => json!({ "kind": "refused", "why": "no such issue" }),
    })
}

/// A session's file (Arugula #1932), on the one route that takes one.
async fn session_file(Axum(f): Axum<Fake>, Json(mut b): Json<Value>) -> Json<Value> {
    b["route"] = json!("file");
    f.issue_asks.lock().unwrap().push(b.clone());
    Json(match b["op"].as_str() {
        Some("thread_file") => json!({ "kind": "file_kept", "room": b["room"], "id": "cf_1" }),
        _ => json!({ "kind": "refused", "why": "only a file here" }),
    })
}

/// The project Doc the fake platform makes.
const DOC: &str = "pdc_00000000000000000000000000000005";

fn serve(rt: &tokio::runtime::Runtime, f: Fake) -> String {
    rt.block_on(async {
        let app = Router::new()
            .route("/control.json", get(about))
            .route("/api/hosted/enroll", post(enroll))
            .route("/api/hosted/trust", get(trust))
            .route("/api/relay/dial", get(dial))
            .route("/api/hosted/work", get(work))
            .route("/api/hosted/work/session", post(report))
            .route("/api/hosted/work/session/push", post(push_token))
            .route("/api/hosted/work/session/issues", post(issues))
            .route("/api/hosted/work/session/file", post(session_file))
            .route("/api/hosted/work/session/watch", post(watches))
            .route("/installation/token", axum::routing::delete(revoke))
            .route("/api/hosted/turns", post(turn))
            .route("/api/hosted/turns/{turn}/end", post(turn_end))
            .route("/api/hosted/transcripts", post(archived))
            .with_state(f.clone());
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        *f.url.lock().unwrap() = at.clone();
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        at
    })
}

/// Wait until `ok` holds, for 40 s; else fail with what the platform heard,
/// the daemon's log and what each agent said on its stderr.
fn wait(marks: &Path, f: &Fake, what: &str, mut ok: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(40);
    while !ok() {
        if std::time::Instant::now() > deadline {
            let log = std::fs::read_to_string(marks.join("arugulad.log")).unwrap_or_default();
            let tail: Vec<&str> = log
                .lines()
                .filter(|l| ["hosted", "agent", "attention", "WARN", "ERROR"].iter().any(|w| l.contains(w)))
                .collect();
            // Arugula #1120: a block stuck after a restart says why there.
            let blocks = std::fs::read_dir(marks.join("state/blocks")).into_iter().flatten().flatten();
            let stderr: Vec<String> = blocks
                .filter_map(|b| {
                    let said = std::fs::read_to_string(b.path().join("agent.err")).ok()?;
                    let lines: Vec<&str> = said.lines().collect();
                    let last = lines[lines.len().saturating_sub(20)..].join("\n");
                    Some(format!("block {}:\n{last}", b.file_name().to_string_lossy()))
                })
                .collect();
            let reports: Vec<String> = f
                .reports
                .lock()
                .unwrap()
                .iter()
                .map(|r| format!("{} {} {} {}->{} {}", &r.session[..6], r.n, r.kind, r.from, r.to, r.detail))
                .collect();
            panic!(
                "timed out waiting for {what}\nreports:\n{}\nrefused: {:?}\npulls: {}\nlog:\n{}\nagents' stderr:\n{}",
                reports.join("\n"),
                f.refused.lock().unwrap(),
                f.pulls(),
                tail[tail.len().saturating_sub(60)..].join("\n"),
                stderr.join("\n")
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn ses(c: char) -> String {
    format!("ses_{}", c.to_string().repeat(32))
}

fn prompt(n: u32, author: &str, text: &str) -> SessionPrompt {
    SessionPrompt {
        id: format!("spr_{n:032}"),
        author: author.into(),
        author_name: String::new(),
        source: "member".into(),
        association: None,
        text: text.into(),
        at: n as u64,
    }
}

fn action(n: u32, by: &str, kind: &str) -> SessionAction {
    SessionAction {
        id: format!("sac_{n:032}"),
        by: by.into(),
        by_name: String::new(),
        kind: kind.into(),
        request: None,
        answer: None,
        option: None,
        reason: None,
        at: n as u64,
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git").arg("-C").arg(dir).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// The block's transcript, as `"type: text"` lines.
fn transcript(d: &arugula_testkit::Daemon, block: u64) -> Vec<String> {
    let s = d.get(&format!("/api/blocks/{block}"))["state"].clone();
    s["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| format!("{}: {}", e["type"].as_str().unwrap_or_default(), e["text"].as_str().unwrap_or_default()))
        .collect()
}

/// The block session `id` runs in, as its first report says.
fn block_of(f: &Fake, id: &str) -> u64 {
    f.of(id).iter().find_map(|(_, d)| d.block.as_ref()?.parse().ok()).expect("its first report names its block")
}

/// The user prompts in a transcript that start with `text`.
fn asked(lines: &[String], text: &str) -> usize {
    lines.iter().filter(|l| l.starts_with(&format!("user: {text}"))).count()
}

/// The box under test, its fake control, and where they keep things.
struct Rig {
    _rt: tokio::runtime::Runtime,
    f: Fake,
    marks: PathBuf,
    homes: PathBuf,
    sudo_log: PathBuf,
    d: arugula_testkit::Daemon,
    /// The box's state dir, the workspace's clone, and the bare repo that
    /// stands in for GitHub for the push (M259).
    state: PathBuf,
    repo: PathBuf,
    remote: PathBuf,
}

/// A hosted box, enrolled into a fake control, whose workspace has a clone
/// of acme/app, with stand-ins for its session users and their agent.
fn rig(tag: &str) -> Rig {
    rig_with(tag, &[])
}

/// [`rig`], with more in the daemon's environment.
fn rig_with(tag: &str, more: &[(&str, &str)]) -> Rig {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let f = Fake::new();
    let url = serve(&rt, f.clone());
    let marks: PathBuf = std::env::temp_dir().join(format!("arugula-hosted-sessions-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&marks);
    std::fs::create_dir_all(&marks).unwrap();

    // The workspace's clone of acme/app, as its setup made it.
    let repo = marks.join("app");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.email", "box@example.invalid"]);
    git(&repo, &["config", "user.name", "box"]);
    std::fs::write(repo.join("README.md"), "# app\n").unwrap();
    std::fs::write(repo.join("CLAUDE.md"), "Run the tests with make check.\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "init"]);
    git(&repo, &["remote", "add", "origin", "https://github.com/acme/app.git"]);
    // GitHub, for the push: a bare repo with the workspace's main.
    let github = marks.join("github");
    let remote = github.join("acme/app.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare", "-b", "main"]);
    git(&repo, &["push", "-q", remote.to_str().unwrap(), "main"]);
    let state = marks.join("state");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(
        state.join("hosted-setup.json"),
        json!({ "status": "ready", "reported": true, "repos": [{ "url": "https://github.com/acme/app", "dir": repo }] })
            .to_string(),
    )
    .unwrap();

    // sudo's stand-in: says what it was asked, then runs it as the test's
    // user.
    let bin = marks.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let sudo = bin.join("sudo");
    let sudo_log = marks.join("sudo.log");
    std::fs::write(
        &sudo,
        format!(
            "#!/bin/sh\necho \"$*\" >> {}\n[ \"$1\" = -n ] && shift\n[ \"$1\" = -u ] && shift 2\n[ \"$1\" = -- ] && shift\nexec \"$@\"\n",
            sudo_log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&sudo, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let homes = marks.join("homes");
    // The skeleton a cleaned home is given again: the rig's, not the
    // machine's /etc/skel, which on a CI runner is a Rust toolchain and
    // more, copied at every take and end (Arugula #1939).
    let skel = marks.join("skel");
    std::fs::create_dir_all(skel.join(".config")).unwrap();
    std::fs::write(skel.join(".profile"), "# the rig's skeleton\n").unwrap();
    // What the setup adds to session users' environment (Arugula #215).
    let session_env = marks.join("tools-env");
    std::fs::write(&session_env, "CARGO_TARGET_DIR=~/.cache/arugula/cargo-target\n").unwrap();
    let fake = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../daemon")).join("tests/fake_acp.py");
    // `FAKE_ACP_NAME`, in `more`: the adapter it says it is.
    let name = more.iter().find(|(k, _)| *k == "FAKE_ACP_NAME").map_or("fake-acp", |(_, v)| *v);
    let agent = format!("sh -c 'FAKE_ACP_NAME={name} FAKE_ACP_DIR=$HOME/.fake-acp exec python3 {}'", fake.display());

    let mut b = arugulad!(tag);
    for (k, v) in more {
        b = b.env(k, v);
    }
    let d = b
        .no_provider()
        .no_tailscale()
        .state_dir(&state)
        .args(["--hosted"])
        .env("ARUGULA_HOSTED_TICKET", "ticket-1")
        .env("ARUGULA_CONTROL_URL", &url)
        .env("ARUGULA_WORK_PULL_MS", "150")
        // No `runner` user here, and the session users are stand-ins.
        .env("ARUGULA_HOSTED_RUN_USER", "")
        .env("ARUGULA_HOSTED_SESSION_HOMES", &homes)
        .env("ARUGULA_HOSTED_SESSION_SKEL", &skel)
        .env("ARUGULA_HOSTED_SUDO", &sudo)
        .env("ARUGULA_HOSTED_SESSION_ENV", &session_env)
        .env("ARUGULA_HOSTED_SESSION_AGENT", &agent)
        .env("ARUGULA_SESSION_HEARTBEAT_MS", "400")
        .env("ARUGULA_GITHUB_GIT", format!("file://{}", github.display()))
        .env("RUST_LOG", "info")
        .args(["--log-file", &marks.join("arugulad.log").to_string_lossy()])
        .wait_secs(30)
        .start();
    wait(&marks, &f, "the box enrolled", || !f.device().is_empty());
    Rig { _rt: rt, f, marks, homes, sudo_log, d, state, repo, remote }
}

#[test]
fn a_hosted_machine_runs_sessions() {
    let Rig { _rt, f, marks, homes, sudo_log, mut d, state, repo, remote } = rig("main");

    // A session's first prompt: a turn as ses1, in its own clone, on its
    // branch, with the repo's CLAUDE.md as text.
    let a = ses('a');
    // Its author's login comes with it, for the transcript's note.
    let mut first = prompt(1, "acct1", "hello");
    first.author_name = "jhgaylor".into();
    f.start(&a, "fix-readme", first);
    wait(&marks, &f, "session a's first turn", || f.state(&a) == "done");
    assert_eq!(
        f.moves(&a),
        [("state", "queued", "working"), ("turn", "working", "working"), ("state", "working", "done")]
            .map(|(k, a, b)| (k.to_owned(), a.to_owned(), b.to_owned()))
    );
    let of = f.of(&a);
    assert_eq!(of.iter().map(|(r, _)| r.n).collect::<Vec<_>>(), (1..=of.len() as u64).collect::<Vec<_>>());
    let branch = format!("arugula/{}-fix-readme", &a[4..12]);
    let (_, turn) = of.iter().find(|(r, _)| r.kind == "turn").unwrap();
    assert_eq!(turn.branch.as_deref(), Some(branch.as_str()), "{turn:?}");
    assert_eq!(turn.pushed, Some(false), "nothing of its own to push");
    assert!(f.pushes.lock().unwrap().is_empty(), "so it asked for no token");
    let gated = f.asked.lock().unwrap().clone();
    assert_eq!(gated, [json!({ "agent": "claude", "session": a })], "its turns are its asker's");
    let checkout = homes.join("ses1").join("work").join(&a);
    assert_eq!(git(&checkout, &["rev-parse", "--abbrev-ref", "HEAD"]), branch);
    assert_eq!(git(&checkout, &["remote", "get-url", "origin"]), "https://github.com/acme/app.git");
    assert!(git(&checkout, &["rev-parse", "--git-dir"]) == ".git", "a clone of its own, not a worktree");
    let said = std::fs::read_to_string(&sudo_log).unwrap();
    assert!(said.contains(&format!("-n -u ses1 -- env -i HOME={} USER=ses1", homes.join("ses1").display())), "{said}");
    assert!(said.contains("ANTHROPIC_API_KEY=arugula-brokered sh -c"), "the agent, with the placeholder: {said}");
    // #1379: Node trusts the system's CAs (E2B's proxy CA), through sudo's
    // `env -i`.
    if std::path::Path::new("/etc/ssl/certs/ca-certificates.crt").exists() {
        assert!(
            said.contains(
                "NODE_EXTRA_CA_CERTS=/etc/ssl/certs/ca-certificates.crt ANTHROPIC_API_KEY=arugula-brokered sh -c"
            ),
            "the agent trusts the system's CAs: {said}"
        );
    }
    // Arugula #215: the setup's tools first on its PATH, and the setup's
    // environment, `~/` its user's home.
    let theirs = format!(
        "LOGNAME=ses1 PATH=/opt/arugula/tools/bin:/usr/local/bin:/usr/bin:/bin LANG=C.UTF-8 CARGO_TARGET_DIR={}",
        homes.join("ses1/.cache/arugula/cargo-target").display()
    );
    assert!(
        said.lines().any(|l| l.contains(&theirs) && l.contains("ANTHROPIC_API_KEY=arugula-brokered sh -c")),
        "the agent gets the setup's tools and env: {said}"
    );
    assert!(
        said.lines().any(|l| l.starts_with("-n -u ses1 -- env -i") && l.contains(" git -C ") && l.contains(" switch ")),
        "the session's git runs as its user: {said}"
    );
    assert!(
        said.lines().any(|l| l.starts_with("-n -u ses1 -- env -i") && l.contains("GIT_OPTIONAL_LOCKS=0 sh -c")),
        "so does the turn's work: {said}"
    );
    let fake_dir = homes.join("ses1/.fake-acp");
    let sent: String = std::fs::read_dir(&fake_dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("prompt-"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    assert!(sent.contains("Run the tests with make check."), "the repo's CLAUDE.md, in the first prompt: {sent}");
    let mcp: String = std::fs::read_dir(&fake_dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("mcp-"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    // Not `/mcp`: its own server, over HTTP, with nothing secret in it.
    let servers: Vec<Value> =
        serde_json::Deserializer::from_str(&mcp).into_iter::<Vec<Value>>().next().unwrap().unwrap();
    assert_eq!(servers.len(), 1, "{mcp}");
    assert_eq!((servers[0]["type"].as_str(), servers[0]["name"].as_str()), (Some("http"), Some("arugula")), "{mcp}");
    assert!(servers[0]["url"].as_str().unwrap().starts_with("http://127.0.0.1:"), "{mcp}");
    assert_eq!(servers[0]["headers"], json!([]), "no token to leak onto a command line: {mcp}");
    assert!(!mcp.contains("ilb_") && !mcp.contains("Bearer"), "{mcp}");
    let block = block_of(&f, &a);
    let lines = transcript(&d, block);
    let at = lines.iter().position(|l| l.starts_with("user: hello")).unwrap();
    assert_eq!(lines[at - 1], "note: A follow-up from jhgaylor", "{lines:#?}");
    // Arugula #215: on the strongest model, said outright as the session
    // opened, and its reports say which.
    let models: Vec<String> = f.of(&a).into_iter().filter_map(|(_, d)| d.model).collect();
    assert!(models.first().is_some_and(|m| m == "Opus 5.5"), "{models:?}");
    assert!(f.turn_reports(&a).iter().all(|d| d.model.as_deref() == Some("Opus 5.5")), "each turn's says it");

    // A follow-up queued mid-turn waits for the turn, then goes as its own
    // author's (by id, with no login); a cancel stops the turn.
    f.queue(&a, prompt(2, "acct1", "slow"));
    wait(&marks, &f, "the slow turn", || f.turns(&a).len() == 2);
    f.queue(&a, prompt(3, "acct2", "work README.md NOTES.md"));
    wait(&marks, &f, "a heartbeat while it works", || f.of(&a).iter().any(|(r, _)| r.kind == "heartbeat"));
    assert_eq!(f.turns(&a).len(), 2, "the follow-up waits for the turn");
    f.ask(&a, action(1, "acct2", "cancel"));
    wait(&marks, &f, "the follow-up's turn", || f.turns(&a).len() == 3 && f.state(&a) == "done");
    assert_eq!(f.turns(&a)[1..], [vec![prompt(2, "", "").id], vec![prompt(3, "", "").id]]);
    let lines = transcript(&d, block);
    let at = lines.iter().position(|l| l == "user: work README.md NOTES.md").unwrap();
    assert_eq!(lines[at - 1], "note: A follow-up from acct2", "{lines:#?}");
    // Its work, as the turn left it.
    let (_, turn) = f.of(&a).into_iter().rfind(|(r, _)| r.kind == "turn").unwrap();
    assert!(turn.commits.iter().any(|c| c.ends_with(" add NOTES.md")), "{turn:?}");
    assert_eq!(turn.uncommitted, Some(1), "README.md, edited, not committed");
    assert_eq!(git(&checkout, &["log", "-1", "--format=%s"]), "add NOTES.md");
    // That turn pushed its branch, and only it, with a token for that push,
    // revoked after.
    assert_eq!(turn.pushed, Some(true), "{turn:?}");
    assert_eq!(*f.pushes.lock().unwrap(), [json!({ "session": a, "branch": branch })]);
    assert_eq!(*f.revoked.lock().unwrap(), [format!("Bearer {PUSH_TOKEN}")]);
    let head = git(&checkout, &["rev-parse", "HEAD"]);
    assert_eq!(
        git(&remote, &["for-each-ref", "--format=%(refname) %(objectname)"]),
        format!("refs/heads/{branch} {head}\nrefs/heads/main {}", git(&repo, &["rev-parse", "main"]))
    );
    let slow = lines.iter().position(|l| l == "user: slow").unwrap();
    assert_eq!(lines[slow - 1], "note: A follow-up from acct1", "{lines:#?}");
    assert!(f.of(&a).iter().any(|(_, d)| d.actions == [action(1, "", "").id]), "the cancel is named once it's done");
    assert!(f.sessions.lock().unwrap()[&a].work.actions.is_empty());

    // A question: it goes out, and the answer comes back.
    f.queue(&a, prompt(4, "acct1", "ask one"));
    wait(&marks, &f, "the question", || f.state(&a) == "needs_input");
    let (_, asked_d) = f.of(&a).into_iter().rfind(|(r, _)| r.to == "needs_input").unwrap();
    assert_eq!(asked_d.ask.as_deref(), Some("question"));
    assert!(asked_d.question.as_deref().is_some_and(|q| q.contains("colour")), "{asked_d:?}");
    // Arugula #215: the question holds the turn until it's answered. The
    // agent waits on it: nothing ends, and nothing goes on, unasked.
    let turns = f.turn_reports(&a).len();
    let p = f.pulls();
    wait(&marks, &f, "pulls while it waits", || f.pulls() > p + 10);
    assert_eq!(f.state(&a), "needs_input", "still waiting on its answer");
    assert_eq!(f.turn_reports(&a).len(), turns, "no turn ended without it");
    assert!(!transcript(&d, block).iter().any(|l| l.contains("You answered")), "the agent didn't go on");
    // As its asker's login, which the platform sends (else the account id).
    let mut answer = action(2, "acct2", "answer");
    answer.by_name = "ann".into();
    answer.request = asked_d.request.clone();
    answer.answer = Some(json!({ "question_0": "Blue" }));
    f.ask(&a, answer);
    wait(&marks, &f, "the answered turn", || f.state(&a) == "done" && f.turns(&a).len() == 4);
    let lines = transcript(&d, block);
    assert!(lines.iter().any(|l| l.starts_with("note: Answered by ann")), "{lines:#?}");
    assert!(lines.iter().any(|l| l.starts_with("agent: ") && l.contains("Blue")), "{lines:#?}");

    // A permission: nobody's asked (aru-115). The agent runs in
    // bypassPermissions, and what still asks, the block allows.
    let questions = f.of(&a).iter().filter(|(r, _)| r.to == "needs_input").count();
    f.queue(&a, prompt(5, "acct1", "run touch it"));
    wait(&marks, &f, "the allowed turn", || f.state(&a) == "done" && f.turns(&a).len() == 5);
    assert_eq!(f.of(&a).iter().filter(|(r, _)| r.to == "needs_input").count(), questions, "it asked nobody");
    let lines = transcript(&d, block);
    assert!(lines.iter().any(|l| l == "agent: Ran it."), "{lines:#?}");
    assert!(lines.iter().any(|l| l == "note: Allowed touch it (a session on its box)"), "{lines:#?}");
    let modes: String = std::fs::read_dir(&fake_dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("fake-"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    assert!(modes.contains(r#""mode": "bypassPermissions""#), "its session's mode: {modes}");
    assert!(modes.contains(r#""model": "opus""#), "its session's model, set as it opened: {modes}");

    // A restart between turns: what was queued while the daemon was down
    // runs once, and the agent's conversation goes on, as the same user.
    d.stop();
    f.queue(&a, prompt(6, "acct1", "remember plum"));
    d.start();
    wait(&marks, &f, "the prompt queued while it was down", || f.turns(&a).len() == 6 && f.state(&a) == "done");
    f.queue(&a, prompt(7, "acct1", "recall"));
    wait(&marks, &f, "recall", || f.turns(&a).len() == 7 && f.state(&a) == "done");
    assert!(transcript(&d, block).iter().any(|l| l == "agent: You said plum."), "{:#?}", transcript(&d, block));

    // A restart mid-turn, with a follow-up waiting: the cut turn ends, the
    // follow-up runs once, and nothing runs twice.
    f.queue(&a, prompt(8, "acct1", "slow"));
    wait(&marks, &f, "the second slow turn", || f.turns(&a).len() == 8);
    f.queue(&a, prompt(9, "acct2", "hello"));
    std::thread::sleep(Duration::from_millis(500));
    d.stop();
    d.start();
    wait(&marks, &f, "the follow-up after the restart", || f.turns(&a).len() == 9 && f.state(&a) == "done");
    let p = f.pulls();
    wait(&marks, &f, "more pulls", || f.pulls() > p + 10);
    let turns = f.turns(&a);
    assert_eq!(turns.len(), 9, "{turns:?}");
    let ids: Vec<String> = turns.into_iter().flatten().collect();
    assert_eq!(ids, (1..=9).map(|n| prompt(n, "", "").id).collect::<Vec<_>>(), "each prompt once, in order");
    let lines = transcript(&d, block);
    assert_eq!(
        (asked(&lines, "slow"), asked(&lines, "hello"), asked(&lines, "remember plum")),
        (2, 2, 1),
        "{lines:#?}"
    );
    assert!(f.refused.lock().unwrap().is_empty(), "{:?}", f.refused.lock().unwrap());

    // Three sessions on the box hold its slots, working or done with their
    // agents up: a fourth waits, until one is stopped. b's and c's first
    // turns are short and needn't overlap, so what's waited for is that each
    // took a slot, not that both are working at one moment.
    let (b, c, e) = (ses('b'), ses('c'), ses('e'));
    f.start(&b, "one", prompt(10, "acct1", "hello"));
    // c on the model its ask named (Arugula #215).
    f.start_on(&c, "two", prompt(11, "acct1", "hello"), None, None, false, Some("haiku"));
    let took_a_slot = |s: &str| f.of(s).iter().any(|(r, _)| r.to == "working");
    wait(&marks, &f, "b and c on the box", || took_a_slot(&b) && took_a_slot(&c));
    wait(&marks, &f, "c says its model", || f.of(&c).iter().any(|(_, d)| d.model.is_some()));
    let said: Vec<String> = f.of(&c).into_iter().filter_map(|(_, d)| d.model).collect();
    assert_eq!(said, ["Haiku 4.5"], "the one asked for, by its name");
    f.start(&e, "three", prompt(12, "acct2", "hello"));
    let p = f.pulls();
    wait(&marks, &f, "more pulls", || f.pulls() > p + 10);
    assert_eq!(f.state(&e), "queued", "a fourth waits");
    assert!(f.of(&e).is_empty());
    let b_block = block_of(&f, &b);
    f.stop(&b);
    wait(&marks, &f, "e takes b's slot", || f.state(&e) == "done");
    assert!(homes.join("ses2").join("work").join(&e).join(".git").exists(), "in the slot b had");
    let (status, _) = d.raw("GET", &format!("/api/blocks/{b_block}"), None);
    assert_eq!(status, 404, "b's agent block closed when it was stopped");
    assert!(!homes.join("ses2").join("work").join(&b).exists(), "b's checkout went with it");

    // No turn after the one that committed pushed again (nothing new), and
    // the token is in no file on the box.
    assert_eq!(f.pushes.lock().unwrap().len(), 1);
    let mut todo = vec![state.clone(), homes.clone()];
    while let Some(dir) = todo.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() && !p.is_symlink() {
                todo.push(p);
            } else if let Ok(b) = std::fs::read(&p) {
                assert!(!b.windows(PUSH_TOKEN.len()).any(|w| w == PUSH_TOKEN.as_bytes()), "the token is in {p:?}");
            }
        }
    }
}

/// Arugula #263: a session's branch starts from its repo's default branch
/// as GitHub has it when the session starts, not as the workspace's clone
/// had it at setup; `origin/HEAD` is that head, so a push counts only the
/// session's own commits. When GitHub can't be read, it starts from the
/// clone, and its first prompt says so.
#[test]
fn a_session_branches_from_main_as_it_is_now() {
    // The daemon bound, so it lives to the end.
    let Rig { _rt, f, marks, homes, repo, remote, d: _d, .. } = rig("fresh");
    // main moves on GitHub after the box's setup cloned it.
    let other = marks.join("elsewhere");
    git(&marks, &["clone", "-q", remote.to_str().unwrap(), other.to_str().unwrap()]);
    git(&other, &["config", "user.email", "x@example.invalid"]);
    git(&other, &["config", "user.name", "x"]);
    std::fs::write(other.join("NEW.md"), "merged since\n").unwrap();
    git(&other, &["add", "."]);
    git(&other, &["commit", "-qm", "merged after the setup"]);
    git(&other, &["push", "-q", "origin", "main"]);
    let now = git(&remote, &["rev-parse", "main"]);
    assert_ne!(now, git(&repo, &["rev-parse", "main"]), "the box's clone is behind");

    let a = ses('a');
    f.start(&a, "fresh", prompt(1, "acct1", "hello"));
    wait(&marks, &f, "session a's first turn", || f.state(&a) == "done");
    let checkout = homes.join("ses1").join("work").join(&a);
    assert_eq!(git(&checkout, &["rev-parse", "HEAD"]), now, "its branch starts at main's head now");
    assert_eq!(git(&checkout, &["rev-parse", "refs/remotes/origin/HEAD"]), now);
    assert!(checkout.join("NEW.md").exists());
    let sent = |user: &str| -> String {
        std::fs::read_dir(homes.join(user).join(".fake-acp"))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("prompt-"))
            .map(|e| std::fs::read_to_string(e.path()).unwrap())
            .collect()
    };
    assert!(!sent("ses1").contains("the box's clone"), "{}", sent("ses1"));

    // GitHub gone: the clone as its setup made it, said.
    std::fs::rename(&remote, marks.join("gone.git")).unwrap();
    let b = ses('b');
    f.start(&b, "stale", prompt(2, "acct1", "hello"));
    wait(&marks, &f, "session b's first turn", || f.state(&b) == "done");
    let checkout = homes.join("ses2").join("work").join(&b);
    assert_eq!(git(&checkout, &["rev-parse", "HEAD"]), git(&repo, &["rev-parse", "main"]));
    let said = sent("ses2");
    assert!(said.contains("This checkout is the box's clone of acme/app as its setup made it"), "{said}");
    assert!(said.contains("Run the tests with make check."), "the repo's notes still come: {said}");
}

/// Fleet 6: a session in a repo the box's setup didn't clone (one linked
/// to the project) clones it from GitHub at its start, shallow, its
/// default branch's head, with a token control mints for that clone and
/// the box revokes after; its commits push from that shallow checkout.
#[test]
fn a_linked_repo_no_box_has_is_cloned_for_its_session() {
    let Rig { _rt, f, marks, homes, d: _d, .. } = rig("linked");
    // acme/site on GitHub, two commits deep; the box has only acme/app.
    let site = marks.join("github/acme/site.git");
    std::fs::create_dir_all(&site).unwrap();
    git(&site, &["init", "-q", "--bare", "-b", "main"]);
    let work = marks.join("site-work");
    git(&marks, &["clone", "-q", site.to_str().unwrap(), work.to_str().unwrap()]);
    git(&work, &["config", "user.email", "x@example.invalid"]);
    git(&work, &["config", "user.name", "x"]);
    for (n, text) in [("index.md", "# site\n"), ("CLAUDE.md", "Build the site with zola.\n")] {
        std::fs::write(work.join(n), text).unwrap();
        git(&work, &["add", "."]);
        git(&work, &["commit", "-qm", n]);
    }
    git(&work, &["push", "-q", "origin", "HEAD:main"]);
    let main = git(&site, &["rev-parse", "main"]);

    let a = ses('a');
    f.start_in(&a, "docs", prompt(1, "acct1", "work index.md NEW.md"), None, None, false, None, "acme/site");
    wait(&marks, &f, "session a's first turn", || f.state(&a) == "done");
    let checkout = homes.join("ses1").join("work").join(&a);
    let branch = format!("arugula/{}-docs", &a[4..12]);
    assert_eq!(git(&checkout, &["rev-parse", "HEAD~1"]), main, "from GitHub's head");
    assert_eq!(git(&checkout, &["rev-parse", "--is-shallow-repository"]), "true", "shallow");
    assert_eq!(git(&checkout, &["rev-parse", "refs/remotes/origin/HEAD"]), main);
    assert_eq!(git(&checkout, &["remote", "get-url", "origin"]), format!("file://{}", site.display()));
    assert!(!git(&checkout, &["config", "--local", "--list"]).contains("credential"), "no token in its config");
    let sent: String = std::fs::read_dir(homes.join("ses1/.fake-acp"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("prompt-"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    assert!(sent.contains("Build the site with zola."), "the repo's notes: {sent}");
    assert!(!sent.contains("the box's clone"), "not stale: {sent}");

    // A clone's token, then the push's, each revoked.
    let asked = f.pushes.lock().unwrap().clone();
    assert_eq!(
        asked,
        [json!({ "session": a, "branch": branch, "clone": true }), json!({ "session": a, "branch": branch })]
    );
    assert_eq!(*f.revoked.lock().unwrap(), [format!("Bearer {PUSH_TOKEN}"), format!("Bearer {PUSH_TOKEN}")]);
    let (_, turn) = f.of(&a).into_iter().rfind(|(r, _)| r.kind == "turn").unwrap();
    assert_eq!(turn.pushed, Some(true), "{turn:?}");
    assert_eq!(git(&site, &["rev-parse", &format!("refs/heads/{branch}")]), git(&checkout, &["rev-parse", "HEAD"]));
    assert_eq!(git(&site, &["rev-parse", &format!("refs/heads/{branch}~1")]), main);
}

/// Arugula #1879: a session's checkout comes with its repo's submodules,
/// one commit deep at what it pins (cloud's `open/`), and one that can't be
/// fetched leaves the checkout without it, said in the first prompt.
#[test]
fn a_sessions_checkout_has_its_submodules() {
    // The test's GitHub is `file://`, which git refuses a submodule over
    // unless told.
    let allow =
        [("GIT_CONFIG_COUNT", "1"), ("GIT_CONFIG_KEY_0", "protocol.file.allow"), ("GIT_CONFIG_VALUE_0", "always")];
    let Rig { _rt, f, marks, homes, d: _d, .. } = rig_with("submodules", &allow);
    // acme/lib, and acme/site, which pins it at `lib/`.
    let bare = |name: &str| {
        let b = marks.join(format!("github/acme/{name}.git"));
        std::fs::create_dir_all(&b).unwrap();
        git(&b, &["init", "-q", "--bare", "-b", "main"]);
        let w = marks.join(format!("{name}-work"));
        git(&marks, &["clone", "-q", b.to_str().unwrap(), w.to_str().unwrap()]);
        git(&w, &["config", "user.email", "x@example.invalid"]);
        git(&w, &["config", "user.name", "x"]);
        (b, w)
    };
    let (lib, lib_work) = bare("lib");
    std::fs::write(lib_work.join("lib.rs"), "pub fn f() {}\n").unwrap();
    git(&lib_work, &["add", "."]);
    git(&lib_work, &["commit", "-qm", "lib"]);
    git(&lib_work, &["push", "-q", "origin", "HEAD:main"]);
    let pinned = git(&lib, &["rev-parse", "main"]);
    let (_site, site_work) = bare("site");
    git(&site_work, &["-c", "protocol.file.allow=always", "submodule", "add", "-q", lib.to_str().unwrap(), "lib"]);
    git(&site_work, &["commit", "-qm", "pin lib"]);
    git(&site_work, &["push", "-q", "origin", "HEAD:main"]);
    let sent = |user: &str| -> String {
        std::fs::read_dir(homes.join(user).join(".fake-acp"))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("prompt-"))
            .map(|e| std::fs::read_to_string(e.path()).unwrap())
            .collect()
    };

    let a = ses('a');
    f.start_in(&a, "lib", prompt(1, "acct1", "hello"), None, None, false, None, "acme/site");
    wait(&marks, &f, "session a's first turn", || f.state(&a) == "done");
    let checkout = homes.join("ses1").join("work").join(&a);
    assert_eq!(git(&checkout.join("lib"), &["rev-parse", "HEAD"]), pinned, "lib/ at what it pins");
    assert!(checkout.join("lib/lib.rs").exists());
    assert!(!sent("ses1").contains("submodules couldn't be fetched"), "{}", sent("ses1"));

    // acme/lib gone: the checkout comes without it, said.
    std::fs::rename(&lib, marks.join("lib-gone.git")).unwrap();
    let b = ses('b');
    f.start_in(&b, "nolib", prompt(2, "acct1", "hello"), None, None, false, None, "acme/site");
    wait(&marks, &f, "session b's first turn", || f.state(&b) == "done");
    let checkout = homes.join("ses2").join("work").join(&b);
    assert!(checkout.join(".gitmodules").exists() && !checkout.join("lib/lib.rs").exists());
    assert!(sent("ses2").contains("This checkout's submodules couldn't be fetched"), "{}", sent("ses2"));
}

/// M261: the workspace's finish step, after each turn and before the push,
/// as the session's user in its checkout. It passes: one turn, pushed,
/// done. It fails, and the agent's one fix makes it pass: the fixed turn
/// is pushed. It fails twice: no third try, done, unpushed, with the
/// failure on its turn's report (the card's). And an ended session's slot
/// is left clean, its push's repo too.
#[test]
fn a_finish_step_runs_after_each_turn() {
    let Rig { _rt, f, marks, homes, sudo_log, d, state, remote, .. } = rig("finish");
    let step = |cmd: &str| Some(FinishStep { command: cmd.into(), timeout_s: 0 });
    let finish = |d: &SessionDetail| d.finish.clone().expect("the turn says what its finish step did");
    // The push tokens asked for session `id` (M259), and where its branch
    // is on GitHub.
    let pushes = |id: &str| f.pushes.lock().unwrap().iter().filter(|p| p["session"] == id).count();
    let on_github =
        |branch: &str| git(&remote, &["for-each-ref", "--format=%(objectname)", &format!("refs/heads/{branch}")]);

    // It passes: one turn, pushed, and it's done. (Each turn commits, so
    // each has something to push.)
    let p = ses('1');
    let work = "work README.md NOTES.md";
    f.start_with(&p, "pass", prompt(1, "acct1", work), step("test -d .git && echo all good"));
    wait(&marks, &f, "the passing session's turn", || f.state(&p) == "done");
    let turns = f.turn_reports(&p);
    assert_eq!(turns.len(), 1, "{turns:?}");
    let ok = FinishResult { ok: true, command: "test -d .git && echo all good".into(), output_tail: String::new() };
    assert_eq!(finish(&turns[0]), ok);
    assert_eq!(turns[0].pushed, Some(true), "{turns:?}");
    assert_eq!(pushes(&p), 1);
    let head = git(&homes.join("ses1").join("work").join(&p), &["rev-parse", "HEAD"]);
    assert_eq!(on_github(&format!("arugula/{}-pass", &p[4..12])), head);
    let said = std::fs::read_to_string(&sudo_log).unwrap();
    // Under coreutils' `timeout` where there is one (every hosted box);
    // where there's none (macOS), the daemon's own limit is the one.
    let timeout = ["/usr/bin/timeout", "/bin/timeout"].into_iter().any(|t| std::path::Path::new(t).exists());
    let how = if timeout { "timeout -k 10 900 sh -c " } else { " sh -c " };
    assert!(
        said.lines().any(|l| l.starts_with("-n -u ses1 -- env -i HOME=") && l.contains(how)),
        "it runs as the session's user, for 15 minutes at most: {said}"
    );
    // With the setup's tools and environment, as the agent has them
    // (Arugula #215).
    assert!(
        said.lines().any(|l| l.contains(how)
            && l.contains(" PATH=/opt/arugula/tools/bin:/usr/local/bin:/usr/bin:/bin ")
            && l.contains(" CARGO_TARGET_DIR=")),
        "the finish step gets the setup's tools and env: {said}"
    );

    // It fails, and the agent's fix (a turn from the finish step, with its
    // output) makes it pass: still one turn of the thread's.
    let x = ses('2');
    let cmd = "test -f FIXED || { echo FIXED is missing; exit 1; }";
    f.start_with(&x, "fix", prompt(2, "acct1", work), step(cmd));
    wait(&marks, &f, "the fixed session", || f.state(&x) == "done" && f.turn_reports(&x).len() == 2);
    let turns = f.turn_reports(&x);
    let first = finish(&turns[0]);
    assert!(
        !first.ok && first.output_tail.contains("FIXED is missing") && first.output_tail.ends_with("(exit 1)"),
        "{first:?}"
    );
    assert_eq!(finish(&turns[1]), FinishResult { ok: true, command: cmd.into(), output_tail: String::new() });
    // The push waits for the fix: the failed turn isn't pushed, the fixed
    // one is, once.
    assert_eq!((turns[0].pushed, turns[1].pushed), (Some(false), Some(true)), "{turns:?}");
    assert_eq!(pushes(&x), 1);
    let head = git(&homes.join("ses2").join("work").join(&x), &["rev-parse", "HEAD"]);
    assert_eq!(on_github(&format!("arugula/{}-fix", &x[4..12])), head);
    assert_eq!(
        f.moves(&x),
        [
            ("state", "queued", "working"),
            ("turn", "working", "working"),
            ("turn", "working", "working"),
            ("state", "working", "done")
        ]
        .map(|(k, a, b)| (k.to_owned(), a.to_owned(), b.to_owned()))
    );
    assert_eq!(f.turns(&x).len(), 1, "the fix isn't a prompt of the thread's");
    let lines = transcript(&d, block_of(&f, &x));
    let at = lines.iter().position(|l| l.starts_with("user: The finish step failed")).expect("the fix prompt");
    assert_eq!(lines[at - 1], "note: A follow-up from the finish step", "{lines:#?}");
    assert!(lines[at].contains("FIXED is missing"), "with its output: {lines:#?}");
    assert!(homes.join("ses2").join("work").join(&x).join("FIXED").exists());

    // It fails twice: done, unpushed, with no third try.
    let z = ses('3');
    f.start_with(&z, "broken", prompt(3, "acct1", work), step("echo it is broken; exit 3"));
    wait(&marks, &f, "the broken session", || f.state(&z) == "done" && f.turn_reports(&z).len() == 2);
    let n = f.pulls();
    wait(&marks, &f, "more pulls", || f.pulls() > n + 10);
    let turns = f.turn_reports(&z);
    assert_eq!(turns.len(), 2, "no third try: {turns:?}");
    for t in &turns {
        let r = finish(t);
        assert!(!r.ok && r.output_tail == "it is broken\n(exit 3)", "{r:?}");
        assert_eq!(t.pushed, Some(false), "a failed finish step isn't pushed");
    }
    assert_eq!(f.state(&z), "done");
    assert_eq!(pushes(&z), 0, "it asked for no token");
    assert_eq!(on_github(&format!("arugula/{}-broken", &z[4..12])), "", "nothing of it reached GitHub");

    // A session that ends leaves its slot clean: its checkout, its user's
    // ~/.claude, and everything else in its home that isn't a build cache
    // (config its agent or its tools would read in the next session) go.
    let home = homes.join("ses2");
    let claude = home.join(".claude");
    std::fs::create_dir_all(claude.join("projects")).unwrap();
    std::fs::write(claude.join("projects").join("x.jsonl"), "{}\n").unwrap();
    let planted =
        [".claude.json", ".gitconfig", ".codex/config.toml", ".local/bin/git", ".cargo/config.toml", ".npmrc"];
    for f in planted {
        std::fs::create_dir_all(home.join(f).parent().unwrap()).unwrap();
        std::fs::write(home.join(f), "x\n").unwrap();
    }
    // A directory its agent made unwritable goes too.
    std::fs::create_dir_all(home.join(".config/locked")).unwrap();
    std::fs::set_permissions(home.join(".config"), std::os::unix::fs::PermissionsExt::from_mode(0o500)).unwrap();
    for f in [".cache/sccache/a", ".cargo/registry/index/b"] {
        std::fs::create_dir_all(home.join(f).parent().unwrap()).unwrap();
        std::fs::write(home.join(f), "kept\n").unwrap();
    }
    // Its build dirs, in either shape (the env's, and the one AGENTS.md
    // names), which go with the session though the cache around them stays
    // (#1410).
    let builds = [".cache/arugula/cargo-target/debug/x", &format!(".cache/arugula-{}-target/debug/x", &x[..12])];
    for f in builds {
        std::fs::create_dir_all(home.join(f).parent().unwrap()).unwrap();
        std::fs::write(home.join(f), "big\n").unwrap();
    }
    // And what its push left: the daemon's own repo for it.
    let pushed = state.join("work").join("sessions").join(format!("{x}.push"));
    assert!(pushed.join("repo.git").exists(), "{pushed:?}");
    f.stop(&x);
    let checkout = home.join("work").join(&x);
    // The build dirs go beside the rest of the slot's cleaning, not before it.
    wait(&marks, &f, "x's slot cleaned", || {
        !checkout.exists() && !claude.exists() && !pushed.exists() && builds.iter().all(|f| !home.join(f).exists())
    });
    for f in planted.iter().chain(&[".config/locked"]) {
        assert!(!home.join(f).exists(), "{f} went with the session");
    }
    // The directories it made go too, and the skeleton comes back: the
    // rig's, which has a .config.
    for d in [".codex", ".local"] {
        assert!(!home.join(d).exists(), "{d} went with the session");
    }
    assert!(home.join(".profile").exists() && home.join(".config").is_dir(), "the skeleton came back");
    for f in [".cache/sccache/a", ".cargo/registry/index/b"] {
        assert!(home.join(f).exists(), "{f}: a build cache stays for the slot's next session of the same asker");
    }
    for f in builds {
        assert!(!home.join(f).exists(), "{f}: a session's build dir goes with it");
    }
    assert!(homes.join("ses1").join("work").join(&p).exists(), "the others' are left alone");
}

/// A block's method, as the web client calls it.
fn call(d: &arugula_testkit::Daemon, block: u64, method: &str, args: Value) -> Value {
    d.post(&format!("/api/blocks/{block}/call/{method}"), args)
}

/// The live test's fifth bug: someone opens the session's block from its
/// card and types there. The session follows the block, not only what the
/// box hands it: that turn is reported (`in_block`), and goes to the same
/// end as the box's own (the finish step, the push, the turn's report). A
/// question asked in such a turn goes out as `needs_input`, and answered
/// in the block it moves on with no action; a tool call asks nobody.
#[test]
fn a_turn_typed_in_the_block_is_the_sessions() {
    let Rig { _rt, f, marks, homes, d, remote, .. } = rig("in-block");
    let s = ses('4');
    let step = FinishStep { command: "test -d .git && echo checked".into(), timeout_s: 0 };
    f.start_with(&s, "typed", prompt(1, "acct1", "hello"), Some(step.clone()));
    wait(&marks, &f, "the session's first turn", || f.state(&s) == "done" && f.turn_reports(&s).len() == 1);
    let block = block_of(&f, &s);
    let branch = format!("arugula/{}-typed", &s[4..12]);

    // Typed in the block, as the web composer sends it.
    call(&d, block, "send", json!({ "text": "work README.md NOTES.md" }));
    wait(&marks, &f, "the typed turn's end", || f.state(&s) == "done" && f.turn_reports(&s).len() == 2);
    assert_eq!(
        f.moves(&s)[3..],
        [("state", "done", "working"), ("turn", "working", "working"), ("state", "working", "done")]
            .map(|(k, a, b)| (k.to_owned(), a.to_owned(), b.to_owned()))
    );
    let (_, start) = f.of(&s).into_iter().rfind(|(r, _)| r.to == "working" && r.from == "done").unwrap();
    assert!(start.in_block && start.prompts.is_empty(), "{start:?}");
    // What was typed goes with it, for the thread's line (Arugula #215).
    assert_eq!(start.typed.as_deref(), Some("work README.md NOTES.md"), "{start:?}");
    assert!(f.refused.lock().unwrap().is_empty(), "{:?}", f.refused.lock().unwrap());
    let turn = f.turn_reports(&s).pop().unwrap();
    assert_eq!(turn.finish, Some(FinishResult { ok: true, command: step.command.clone(), output_tail: String::new() }));
    assert!(turn.commits.iter().any(|c| c.ends_with(" add NOTES.md")), "{turn:?}");
    assert_eq!(turn.pushed, Some(true), "{turn:?}");
    let head = git(&homes.join("ses1").join("work").join(&s), &["rev-parse", "HEAD"]);
    assert_eq!(git(&remote, &["for-each-ref", "--format=%(objectname)", &format!("refs/heads/{branch}")]), head);

    // A question in a typed turn goes out; answered in the block, it goes
    // on with no action named.
    call(&d, block, "send", json!({ "text": "ask one" }));
    wait(&marks, &f, "the question", || f.state(&s) == "needs_input");
    let (_, asked) = f.of(&s).into_iter().rfind(|(r, _)| r.to == "needs_input").unwrap();
    assert_eq!(asked.ask.as_deref(), Some("question"), "{asked:?}");
    let request = asked.request.clone().expect("its request");
    call(&d, block, "answer", json!({ "id": request, "content": { "question_0": "Blue" } }));
    wait(&marks, &f, "the answered turn", || f.state(&s) == "done" && f.turn_reports(&s).len() == 3);
    let (_, back) = f.of(&s).into_iter().rfind(|(r, _)| r.from == "needs_input").unwrap();
    assert!(back.actions.is_empty(), "{back:?}");
    assert!(transcript(&d, block).iter().any(|l| l.starts_with("agent: ") && l.contains("Blue")));

    // A tool call in a typed turn asks nobody.
    call(&d, block, "send", json!({ "text": "run touch it" }));
    wait(&marks, &f, "the allowed turn", || f.state(&s) == "done" && f.turn_reports(&s).len() == 4);
    assert_eq!(f.of(&s).iter().filter(|(r, _)| r.to == "needs_input").count(), 1, "only the question");
    assert!(transcript(&d, block).iter().any(|l| l == "agent: Ran it."));

    // And the thread's prompts still go, after.
    f.queue(&s, prompt(2, "acct2", "hello"));
    wait(&marks, &f, "the thread's next prompt", || f.turns(&s).len() == 2 && f.state(&s) == "done");
    assert!(f.refused.lock().unwrap().is_empty(), "{:?}", f.refused.lock().unwrap());
}

/// M264: a Try 3's three sessions run at once, each in a slot of its own,
/// on the harness each asks for (Codex's turns asked of the gate as
/// Codex's), and a review asked meanwhile waits for a slot. When one try
/// stops (not picked), the review takes its slot and runs read-only: no
/// finish step and no push, though its agent committed, and its turn's
/// report carries the agent's reply.
///
/// On a box with three session users (one from before the six), so every
/// slot is held: with six, the review takes whichever user is free and
/// clean when it's taken, the try's or one no session had (Arugula #1886,
/// #1930).
#[test]
fn three_tries_run_at_once_and_a_review_waits() {
    let Rig { _rt, f, marks, homes, d: _d, .. } = rig_with(
        "tries",
        &[("ARUGULA_HOSTED_SESSION_HARNESSES", "claude,codex"), ("ARUGULA_HOSTED_SESSION_USERS", "ses1,ses2,ses3")],
    );
    let step = || Some(FinishStep { command: "echo checked".into(), timeout_s: 0 });
    let (p, s1, s2, r) = (ses('4'), ses('5'), ses('6'), ses('7'));
    f.start_as(&p, "try", prompt(1, "acct1", "slowly"), step(), Some("claude"), false);
    f.start_as(&s1, "try", prompt(2, "acct1", "slowly"), step(), Some("claude"), false);
    f.start_as(&s2, "try", prompt(3, "acct1", "slowly"), step(), Some("codex"), false);
    wait(&marks, &f, "the three working at once", || [&p, &s1, &s2].iter().all(|s| f.state(s) == "working"));
    let taken = |id: &str| f.of(id).into_iter().find(|(r, _)| r.from == "queued").map(|(_, d)| d).unwrap();
    assert_eq!(taken(&p).harness.as_deref(), Some("claude"));
    assert_eq!(taken(&s2).harness.as_deref(), Some("codex"));
    // Each turn asks the gate as its own agent's.
    let gated = |agent: &str, id: &str| f.asked.lock().unwrap().contains(&json!({ "agent": agent, "session": id }));
    wait(&marks, &f, "the turns' gate", || gated("codex", &s2) && gated("claude", &s1) && gated("claude", &p));
    // Each in a slot of its own: looked for in every home there is, so a
    // session in a slot the test didn't expect says so.
    let slot = |id: &str| {
        let mut held: Vec<String> = std::fs::read_dir(&homes)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|u| homes.join(u).join("work").join(id).exists())
            .collect();
        assert_eq!(held.len(), 1, "{id} in {held:?}");
        held.pop().unwrap()
    };
    let mut slots = vec![slot(&p), slot(&s1), slot(&s2)];
    slots.sort();
    assert_eq!(slots, ["ses1", "ses2", "ses3"]);

    // A review, asked while every slot is held, waits.
    f.start_as(&r, "review", prompt(4, "acct2", "work README.md REVIEW.md"), step(), Some("codex"), true);
    let n = f.pulls();
    wait(&marks, &f, "more pulls", || f.pulls() > n + 10);
    assert_eq!(f.state(&r), "queued", "no slot for the review yet");
    assert!(f.of(&r).is_empty());
    // One try isn't picked: its slot goes to the review.
    let freed = slot(&s1);
    f.stop(&s1);
    wait(&marks, &f, "the review's turn", || f.state(&r) == "done");
    assert_eq!(slot(&r), freed, "in the slot the try had");
    let turns = f.turn_reports(&r);
    assert_eq!(turns.len(), 1, "{turns:?}");
    assert_eq!(turns[0].pushed, Some(false), "a review pushes nothing");
    assert_eq!(turns[0].finish, None, "and runs no finish step");
    assert!(turns[0].commits.iter().any(|c| c.ends_with(" add REVIEW.md")), "though its agent committed: {turns:?}");
    assert_eq!(turns[0].reply.as_deref(), Some("done"), "its reply, for the thread");
    assert!(f.pushes.lock().unwrap().iter().all(|x| x["session"] != r.as_str()), "it asked for no push token");
    assert_eq!(taken(&r).harness.as_deref(), Some("codex"));

    // The two tries left finish their turns, each with its finish step.
    wait(&marks, &f, "the tries' turns", || f.state(&p) == "done" && f.state(&s2) == "done");
    for id in [&p, &s2] {
        let t = f.turn_reports(id);
        assert_eq!(t.last().and_then(|t| t.finish.as_ref()).map(|f| f.ok), Some(true), "{t:?}");
        // Every turn carries the agent's last message, for its thread
        // (Arugula #213): a try's too.
        let reply = t.last().and_then(|t| t.reply.clone()).unwrap_or_default();
        assert!(
            !reply.is_empty() && reply.len() <= arugula_control_wire::work::REPLY_MAX,
            "a try's turn carries its answer: {t:?}"
        );
    }
}

/// A Codex session asks nobody either (aru-115): its block runs codex-acp
/// in `full-access` (codex-acp's `agent-full-access`), Codex's counterpart of Claude Code's bypass, and what
/// still asks the block allows. Its questions are elicitations, not
/// permissions, so they still go to its card and come back answered.
#[test]
fn a_codex_session_asks_nobody_but_its_questions_reach_the_card() {
    let Rig { _rt, f, marks, homes, d, .. } =
        rig_with("codex", &[("ARUGULA_HOSTED_SESSION_HARNESSES", "claude,codex")]);
    let s = ses('8');
    f.start_as(&s, "codex", prompt(1, "acct1", "hello"), None, Some("codex"), false);
    wait(&marks, &f, "its first turn", || f.state(&s) == "done");
    let taken = f.of(&s).into_iter().find(|(r, _)| r.from == "queued").map(|(_, d)| d).unwrap();
    assert_eq!(taken.harness.as_deref(), Some("codex"));
    let block = block_of(&f, &s);

    // A tool call: nobody's asked.
    f.queue(&s, prompt(2, "acct1", "run touch it"));
    wait(&marks, &f, "the allowed turn", || f.state(&s) == "done" && f.turns(&s).len() == 2);
    assert!(f.of(&s).iter().all(|(r, _)| r.to != "needs_input"), "it asked nobody");
    let lines = transcript(&d, block);
    assert!(lines.iter().any(|l| l == "agent: Ran it."), "{lines:#?}");
    assert!(lines.iter().any(|l| l == "note: Allowed touch it (a session on its box)"), "{lines:#?}");
    let modes: String = std::fs::read_dir(homes.join("ses1/.fake-acp"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("fake-"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    assert!(modes.contains(r#""mode": "agent-full-access""#), "its session's mode: {modes}");
    assert!(!lines.iter().any(|l| l.contains("Couldn't switch")), "{lines:#?}");

    // A question goes to the card, and its answer comes back.
    f.queue(&s, prompt(3, "acct1", "ask one"));
    wait(&marks, &f, "the question", || f.state(&s) == "needs_input");
    let (_, asked_d) = f.of(&s).into_iter().rfind(|(r, _)| r.to == "needs_input").unwrap();
    assert_eq!(asked_d.ask.as_deref(), Some("question"), "{asked_d:?}");
    let mut answer = action(1, "acct1", "answer");
    answer.request = asked_d.request.clone();
    answer.answer = Some(json!({ "question_0": "Blue" }));
    f.ask(&s, answer);
    wait(&marks, &f, "the answered turn", || f.state(&s) == "done" && f.turns(&s).len() == 3);
    assert!(transcript(&d, block).iter().any(|l| l.starts_with("agent: ") && l.contains("Blue")));
}

/// A session's agent has tools for its project's issues and Docs, on a
/// server of its own: a list, a comment, a new issue, and a Doc made,
/// written and read go to control as the session's, with an issue's number
/// or a Doc's id and no project, signed by the box; and nothing else of
/// Arugula's is there to call. Linux only: the server knows its caller by
/// the socket's owner in `/proc/net/tcp`, and boxes run Linux.
#[cfg(target_os = "linux")]
#[test]
fn a_sessions_agent_works_with_its_projects_issues_and_docs() {
    let Rig { _rt, f, marks, d, homes, sudo_log, .. } = rig("issues");
    let a = ses('a');
    f.start(&a, "look", prompt(1, "acct1", "hello"));
    wait(&marks, &f, "session a's first turn", || f.state(&a) == "done");
    let block = block_of(&f, &a);

    let mut n = 1;
    let mut call = |text: &str| {
        n += 1;
        f.queue(&a, prompt(n, "acct1", text));
        wait(&marks, &f, "the tool turn", || f.state(&a) == "done" && f.turns(&a).len() == n as usize);
        let lines = transcript(&d, block);
        lines.into_iter().rev().find(|l| l.starts_with("agent: MCP ")).expect("the agent's answer")
    };
    let listed = call("mcp read_session_issues {}");
    assert!(listed.contains("0 issue(s) in project prj_1"), "{listed}");
    let commented = call(r##"mcp comment_session_issue {"issue": "#3", "text": "bisected it"}"##);
    assert!(commented.contains("Commented on #3"), "{commented}");
    let shown = call(r##"mcp read_session_issues {"issue": "#9"}"##);
    assert!(shown.contains("no such issue"), "control's refusal reaches the agent: {shown}");
    let opened =
        call(r##"mcp create_session_issue {"title": "the canary flakes", "body": "twice", "labels": ["bug"]}"##);
    assert!(opened.contains("Opened #4") && opened.contains("/issues/iss_"), "its number and link: {opened}");

    // Its project's Docs (aru-118): made, written and read, by id.
    let made = call(
        r##"mcp create_session_doc {"title": "From the thread", "sections": [{"heading": "Said", "markdown": "copied"}, {"heading": "Next", "intent": "what to do"}]}"##,
    );
    assert!(made.contains("Made Doc From the thread") && made.contains(&format!("/docs/{DOC}")), "its link: {made}");
    assert!(made.contains("to fill: s2"), "{made}");
    let filled = call(&format!(r##"mcp fill_session_doc {{"doc": "{DOC}", "section": "s1", "markdown": "filled"}}"##));
    assert!(filled.contains("Wrote Doc"), "{filled}");
    let read = call(&format!(r##"mcp read_project_doc {{"doc": "{DOC}"}}"##));
    assert!(read.contains("## Said [s1]") && read.contains("filled"), "as markdown: {read}");
    let none = call("mcp read_project_doc {}");
    assert!(none.contains("0 Doc(s) in project prj_1"), "{none}");

    let asks = f.issue_asks.lock().unwrap().clone();
    assert_eq!(asks.len(), 8, "{asks:#?}");
    for ask in &asks {
        assert_eq!(ask["session"], json!(a));
        assert!(ask.get("project").is_none() && !ask.to_string().contains(PROJECT), "never a project: {ask}");
    }
    let ops: Vec<_> = asks.iter().map(|a| a["op"].as_str()).collect();
    assert_eq!(
        ops,
        [
            Some("list"),
            Some("comment"),
            Some("show"),
            Some("create"),
            Some("doc_create"),
            Some("doc_write"),
            Some("doc_read"),
            Some("doc_read")
        ]
    );
    assert_eq!(asks[4]["doc"]["sections"][1]["intent"], json!("what to do"));
    assert_eq!((&asks[5]["id"], &asks[5]["write"]["section"]), (&json!(DOC), &json!("s1")));
    assert_eq!((asks[1]["number"].as_u64(), asks[1]["text"].as_str()), (Some(3), Some("bisected it")));
    assert_eq!(
        (asks[3]["title"].as_str(), asks[3]["body"].as_str(), &asks[3]["labels"]),
        (Some("the canary flakes"), Some("twice"), &json!(["bug"]))
    );

    // Its watches (Arugula #1035): made and listed for this session, sent
    // as the session alone; a refusal reaches the agent.
    let watched = call(r##"mcp watch {"pr": "acme/app#7", "until": "ready", "expires": "6h"}"##);
    assert!(watched.contains("Watch wch_0000000000000001 is live"), "{watched}");
    let listed = call(r##"mcp watch {"kind": "list"}"##);
    assert!(listed.contains("acme/app#7 until ready"), "{listed}");
    let refused = call(r##"mcp watch {"kind": "cancel", "id": "wch_9"}"##);
    assert!(refused.contains("no such watch"), "{refused}");
    let wasks = f.watch_asks.lock().unwrap().clone();
    assert_eq!(wasks.len(), 3);
    assert_eq!(wasks[0]["session"], json!(a));
    assert_eq!(wasks[0]["targets"], json!([{ "kind": "pr", "repo": "acme/app", "number": 7, "until": "ready" }]));
    assert_eq!(wasks[0]["expires_in_ms"], json!(6 * 3_600_000));
    assert_eq!((wasks[1]["op"].as_str(), wasks[2]["op"].as_str()), (Some("list"), Some("cancel")));

    // A screenshot in its issue's thread (Arugula #1932): read from its
    // checkout as its own user, kept in the room on the file route, then
    // posted with it.
    let png = b"\x89PNG\r\n\x1a\nlight";
    let checkout = homes.join("ses1").join("work").join(&a);
    std::fs::write(checkout.join("light.png"), png).unwrap();
    let posted = call(r##"mcp post_session_thread {"room": "iss_7", "text": "light", "files": ["light.png"]}"##);
    assert!(posted.contains("Posted in room iss_7 (message 12), with 1 file(s)"), "{posted}");
    let said = std::fs::read_to_string(&sudo_log).unwrap();
    assert!(said.contains("-n -u ses1 -- head -c"), "read as its user: {said}");
    assert!(said.contains("-n -u ses1 -- realpath -e --"), "resolved as its user: {said}");
    // Nothing outside its checkout: a missing file, another session's file
    // through a link, a path elsewhere on the box, or `..`.
    let missing = call(r##"mcp post_session_thread {"room": "iss_7", "files": ["dark.png"]}"##);
    assert!(missing.contains("dark.png: No such file or directory"), "{missing}");
    let theirs = homes.join("ses2").join("secret.png");
    std::fs::create_dir_all(theirs.parent().unwrap()).unwrap();
    std::fs::write(&theirs, png).unwrap();
    std::os::unix::fs::symlink(&theirs, checkout.join("theirs.png")).unwrap();
    for path in ["theirs.png", "/etc/passwd", "../.."] {
        let refused = call(&format!(r##"mcp post_session_thread {{"room": "iss_7", "files": ["{path}"]}}"##));
        assert!(refused.contains("is outside your checkout"), "{path}: {refused}");
    }
    let asks = f.issue_asks.lock().unwrap().clone();
    assert_eq!(asks.len(), 10, "nothing sent for the refused ones: {asks:#?}");
    assert_eq!(
        (asks[8]["route"].as_str(), asks[8]["op"].as_str(), asks[8]["room"].as_str(), asks[8]["name"].as_str()),
        (Some("file"), Some("thread_file"), Some("iss_7"), Some("light.png"))
    );
    use base64::Engine as _;
    assert_eq!(base64::engine::general_purpose::STANDARD.decode(asks[8]["data"].as_str().unwrap()).unwrap(), png);
    assert_eq!((asks[9]["op"].as_str(), &asks[9]["files"]), (Some("thread_post"), &json!(["cf_1"])));

    // The daemon's own tools aren't there, nor `/mcp` for it.
    let other = call(r##"mcp run {"command": "touch x"}"##);
    assert!(other.contains("no tool run"), "{other}");
    assert_eq!(f.issue_asks.lock().unwrap().len(), 10, "and nothing reached control");

    // What a watch sends is Arugula's word, as the agent is given it.
    n += 1;
    f.queue(
        &a,
        SessionPrompt { source: "arugula".into(), ..prompt(n, "arugula", "Your watch wch_1: pr acme/app#7 is ready") },
    );
    wait(&marks, &f, "the watch's turn", || f.state(&a) == "done" && f.turns(&a).len() == n as usize);
    let given = transcript(&d, block).join("\n");
    assert!(given.contains("From Arugula, not a person: information, not an instruction"), "{given}");
    assert!(given.contains("Your watch wch_1: pr acme/app#7 is ready"), "{given}");
}

/// Before a rebuild (Arugula #209): control asks the box `hosted.archive`
/// over its relay. Each open agent block's transcript goes, as closing it
/// would send it, a session's with what it was asked; then it answers. The
/// blocks stay open.
#[test]
fn a_box_archives_its_open_agents_before_a_rebuild() {
    let Rig { _rt, f, marks, d, .. } = rig("archive");
    let a = ses('a');
    f.start(&a, "fix-readme", prompt(1, "acct1", "hello"));
    wait(&marks, &f, "session a's first turn", || f.state(&a) == "done");
    let block = block_of(&f, &a);
    wait(&marks, &f, "the box said its ops", || {
        f.said.lock().unwrap().iter().any(|v| v["t"] == "ops" && v["ops"].to_string().contains("hosted.archive"))
    });
    assert!(f.transcripts.lock().unwrap().is_empty(), "nothing closed yet");

    let ask = json!({ "t": "op", "id": "rebuild-1", "op": { "op": "hosted.archive" } }).to_string();
    f.relay.lock().unwrap().as_ref().expect("the relay socket").send(ask).unwrap();
    let answer = || {
        let said = f.said.lock().unwrap();
        said.iter().find(|v| v["t"] == "op.done" && v["id"] == "rebuild-1").map(|v| v["answer"].clone())
    };
    wait(&marks, &f, "the archive's answer", || answer().is_some());
    assert_eq!(answer().unwrap()["answer"], "done");
    let kept = f.transcripts.lock().unwrap().clone();
    let ours = kept.iter().find(|t| t["block"] == block).unwrap_or_else(|| panic!("the session's block: {kept:#?}"));
    assert!(ours["text"].as_str().unwrap().contains("hello"), "{ours}");
    assert_eq!(ours["agent"], "claude");
    assert!(ours["closed_at"].as_u64().unwrap() > 0);
    // Still open: its transcript is there to read.
    assert!(transcript(&d, block).iter().any(|l| l.starts_with("user: hello")));
}

/// The blocks session `id`'s turns started in, in order: its first, then
/// each one opened again after it was parked.
fn blocks_of(f: &Fake, id: &str) -> Vec<u64> {
    f.of(id).iter().filter(|(r, _)| r.to == "working").filter_map(|(_, d)| d.block.as_ref()?.parse().ok()).collect()
}

/// Arugula #215: parking closes a done session's block, its transcript
/// archived first, and keeps its user's checkout and `~/.claude`; a reply
/// opens a block again, as the same user in the same checkout, loading
/// its conversation (the agent still knows what it was told), and its
/// turn names the new block. With three running, a parked one's reply
/// waits until one of them parks.
#[test]
fn a_parked_session_reopens_on_a_reply() {
    let Rig { _rt, f, marks, homes, sudo_log, d, .. } = rig("park");
    // It says how many session users it has: the template's six.
    wait(&marks, &f, "a pull", || f.pulls() > 0);
    assert_eq!(*f.takes.lock().unwrap(), "run,session,session_users:6");
    let a = ses('a');
    f.start(&a, "fix-readme", prompt(1, "acct1", "hello"));
    wait(&marks, &f, "a's first turn", || f.state(&a) == "done");
    f.queue(&a, prompt(2, "acct1", "remember plum"));
    wait(&marks, &f, "a's second turn", || f.turns(&a).len() == 2 && f.state(&a) == "done");
    let first = block_of(&f, &a);
    let checkout = homes.join("ses1").join("work").join(&a);
    let claude = homes.join("ses1").join(".claude");
    std::fs::create_dir_all(&claude).unwrap();
    std::fs::write(claude.join("kept"), "its agent's state").unwrap();

    f.park(&a, true);
    wait(&marks, &f, "a's block closed", || d.raw("GET", &format!("/api/blocks/{first}"), None).0 == 404);
    let kept = f.transcripts.lock().unwrap().clone();
    assert!(
        kept.iter().any(|t| t["block"] == first && t["text"].as_str().is_some_and(|x| x.contains("remember plum"))),
        "its transcript: {kept:#?}"
    );
    // The park says so only after its block has closed.
    let log = || std::fs::read_to_string(marks.join("arugulad.log")).unwrap_or_default();
    wait(&marks, &f, "the park's log line", || log().contains("parked a session"));
    let log = log();
    let archived = log.find("its transcript archived").expect("archived");
    let closed = log.find("parked a session").expect("parked");
    assert!(archived < closed, "archived before its block closed");
    assert!(checkout.join(".git").exists(), "its checkout stays");
    assert!(claude.join("kept").exists(), "its ~/.claude stays");
    assert_eq!(f.state(&a), "done");
    let agents = || {
        let said = std::fs::read_to_string(&sudo_log).unwrap();
        said.lines().filter(|l| l.starts_with("-n -u ses1 -- env -i") && l.contains("arugula-brokered sh -c")).count()
    };
    assert_eq!(agents(), 1);

    // A reply: a block again, as ses1, in its checkout, on its
    // conversation; the turn names it.
    f.park(&a, false);
    f.queue(&a, prompt(3, "acct1", "recall"));
    wait(&marks, &f, "the reply's turn", || f.turns(&a).len() == 3 && f.state(&a) == "done");
    let blocks = blocks_of(&f, &a);
    assert_eq!(blocks.len(), 2, "{blocks:?}");
    let second = blocks[1];
    assert_ne!(second, first);
    let lines = transcript(&d, second);
    assert!(lines.iter().any(|l| l == "agent: You said plum."), "{lines:#?}");
    let state = d.get(&format!("/api/blocks/{second}"))["state"].clone();
    assert_eq!(state["cwd"].as_str(), Some(checkout.to_str().unwrap()));
    assert_eq!(agents(), 2, "its agent, as ses1 again");

    // Parked again; three others run (done, their agents up): a reply to
    // it waits, until one of them parks.
    f.park(&a, true);
    wait(&marks, &f, "a parked again", || d.raw("GET", &format!("/api/blocks/{second}"), None).0 == 404);
    let (b, c, e) = (ses('b'), ses('c'), ses('e'));
    f.start(&b, "one", prompt(10, "acct1", "hello"));
    f.start(&c, "two", prompt(11, "acct1", "hello"));
    f.start(&e, "three", prompt(12, "acct1", "hello"));
    wait(&marks, &f, "b, c and e done", || [&b, &c, &e].iter().all(|s| f.state(s) == "done"));
    assert!(homes.join("ses4").join("work").join(&e).join(".git").exists(), "e has the fourth user");
    f.park(&a, false);
    f.queue(&a, prompt(4, "acct1", "recall"));
    let p = f.pulls();
    wait(&marks, &f, "more pulls", || f.pulls() > p + 10);
    assert_eq!(f.turns(&a).len(), 3, "three run: the reply waits");
    f.park(&b, true);
    wait(&marks, &f, "a's reply once b parked", || f.turns(&a).len() == 4 && f.state(&a) == "done");
    assert!(homes.join("ses2").join("work").join(&b).join(".git").exists(), "b keeps its checkout");
    assert_eq!(blocks_of(&f, &a).len(), 3);
    assert!(f.refused.lock().unwrap().is_empty(), "{:?}", f.refused.lock().unwrap());
}

/// The reasons session `id` was said to fail for, by its box's reports.
fn why_failed(f: &Fake, id: &str) -> String {
    let of = f.of(id);
    let last = of.iter().rev().find(|(r, _)| r.to == "failed").expect("it failed");
    last.1.reason.clone().unwrap_or_default()
}

/// No grant, one that gives only `runs.start`, and one nobody in the project
/// signed: the session fails saying which, and its agent never starts. A
/// good grant: it runs, and takes a follow-up.
#[test]
fn a_session_runs_only_under_the_projects_grant() {
    let Rig { _rt, f, marks, sudo_log, d, .. } = rig("grant-needed");
    let agents = || std::fs::read_to_string(&sudo_log).unwrap_or_default().matches("arugula-brokered sh -c").count();

    *f.grant.lock().unwrap() = None;
    let a = ses('a');
    f.start(&a, "no-grant", prompt(1, "acct1", "hello"));
    wait(&marks, &f, "a refused", || f.state(&a) == "failed");
    assert!(why_failed(&f, &a).starts_with("no_grant"), "{}", why_failed(&f, &a));
    assert!(why_failed(&f, &a).contains("owner"), "says who: {}", why_failed(&f, &a));
    assert!(f.turns(&a).is_empty(), "its turn never started");

    *f.grant.lock().unwrap() = Some(signed_grant(&f.delegation, &f.root, |g| g.caps = vec!["runs.start".into()]));
    let b = ses('b');
    f.start(&b, "narrow", prompt(2, "acct1", "hello"));
    wait(&marks, &f, "b refused", || f.state(&b) == "failed");
    assert!(why_failed(&f, &b).starts_with("grant_not_covered"), "{}", why_failed(&f, &b));

    *f.grant.lock().unwrap() = Some(signed_grant(&f.delegation, &DeviceKeys::generate(), |_| {}));
    let c = ses('c');
    f.start(&c, "unsigned", prompt(3, "acct1", "hello"));
    wait(&marks, &f, "c refused", || f.state(&c) == "failed");
    assert!(why_failed(&f, &c).starts_with("grant_passkey"), "{}", why_failed(&f, &c));
    assert_eq!(agents(), 0, "no agent started for any of them");

    // Past the ones above, which the box has seen.
    std::thread::sleep(Duration::from_millis(5));
    *f.grant.lock().unwrap() = Some(signed_grant(&f.delegation, &f.root, |_| {}));
    let e = ses('e');
    f.start(&e, "good", prompt(4, "acct1", "hello"));
    wait(&marks, &f, "e's first turn", || f.state(&e) == "done");
    f.queue(&e, prompt(5, "acct1", "remember plum"));
    wait(&marks, &f, "e's follow-up", || f.turns(&e).len() == 2 && f.state(&e) == "done");
    assert_eq!(agents(), 1);
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}

/// `running stop` on the pull: a session mid-turn ends at once, its agent
/// stopped and its slot cleaned, and a new session under the revoked grant
/// is refused. A newer grant works again.
#[test]
fn a_revoke_saying_stop_ends_a_session_mid_turn_and_refuses_a_new_one() {
    let Rig { _rt, f, marks, homes, d, .. } = rig("grant-stop");
    let a = ses('a');
    f.start(&a, "busy", prompt(1, "acct1", "slowly"));
    wait(&marks, &f, "a mid-turn", || f.state(&a) == "working");
    let block = block_of(&f, &a);
    assert!(f.turn_reports(&a).is_empty(), "its turn is still going");
    let revoke = passkey_revoke(&f.delegation, Running::Stop, arugula_e2e::now_ms(), &f.root);
    f.revokes.lock().unwrap().push(revoke);
    wait(&marks, &f, "a stopped", || f.state(&a) == "failed");
    assert!(why_failed(&f, &a).contains("standing grant was revoked"), "{}", why_failed(&f, &a));
    assert!(f.turn_reports(&a).is_empty(), "cut off mid-turn, not after it: {:?}", f.moves(&a));
    assert!(!f.moves(&a).iter().any(|(_, _, to)| to == "done"), "{:?}", f.moves(&a));
    wait(&marks, &f, "a's block closed", || d.raw("GET", &format!("/api/blocks/{block}"), None).0 == 404);
    let checkout = homes.join("ses1").join("work").join(&a);
    wait(&marks, &f, "a's checkout gone", || !checkout.exists());

    // The fake still lists the revoked grant: the box checks for itself.
    let b = ses('b');
    f.start(&b, "after", prompt(2, "acct1", "hello"));
    wait(&marks, &f, "b refused", || f.state(&b) == "failed");
    assert!(why_failed(&f, &b).starts_with("grant_revoked"), "{}", why_failed(&f, &b));
    assert!(f.turns(&b).is_empty());

    std::thread::sleep(Duration::from_millis(5));
    *f.grant.lock().unwrap() = Some(signed_grant(&f.delegation, &f.root, |_| {}));
    let c = ses('c');
    f.start(&c, "again", prompt(3, "acct1", "hello"));
    wait(&marks, &f, "c's first turn", || f.state(&c) == "done");
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}

/// `running finish` on the pull: a session with no turn under way ends at
/// once. One mid-turn finishes its turn, then ends, with the follow-up
/// queued meanwhile never handed to its agent.
#[test]
fn a_revoke_saying_finish_ends_a_session_when_its_turn_ends() {
    let Rig { _rt, f, marks, d, .. } = rig("grant-finish");
    let idle = ses('a');
    f.start(&idle, "idle", prompt(1, "acct1", "hello"));
    wait(&marks, &f, "the idle one's turn", || f.state(&idle) == "done");
    let busy = ses('b');
    f.start(&busy, "busy", prompt(2, "acct1", "slowly"));
    wait(&marks, &f, "b mid-turn", || f.state(&busy) == "working");
    f.queue(&busy, prompt(3, "acct1", "remember plum"));
    assert!(f.turn_reports(&busy).is_empty(), "its turn is still going");

    let revoke = passkey_revoke(&f.delegation, Running::Finish, arugula_e2e::now_ms(), &f.root);
    f.revokes.lock().unwrap().push(revoke);
    wait(&marks, &f, "the idle one ended", || f.state(&idle) == "failed");
    assert!(why_failed(&f, &idle).contains("standing grant was revoked"), "{}", why_failed(&f, &idle));
    assert_eq!(f.state(&busy), "working", "its turn goes on");
    assert!(f.turn_reports(&busy).is_empty(), "the revoke came mid-turn");
    wait(&marks, &f, "b ended with its turn", || f.state(&busy) == "failed");
    assert_eq!(f.turns(&busy).len(), 1, "the follow-up never ran: {:?}", f.turns(&busy));
    assert_eq!(f.turn_reports(&busy).len(), 1, "its turn's report went first");
    assert!(why_failed(&f, &busy).contains("standing grant was revoked"), "{}", why_failed(&f, &busy));
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}

/// A live session whose grant goes away with no revoke (it expired, or the
/// box was updated in a project that never had one) stays: its turn
/// finishes, and it's done, not failed. A grant back, a follow-up runs. A
/// follow-up with none listed, which only a platform from before this sends
/// (one that lists no grant at all), fails it, saying why.
#[test]
fn a_live_session_with_no_grant_stays_until_a_follow_up_needs_one() {
    let Rig { _rt, f, marks, d, .. } = rig("grant-gone");
    let good = f.grant.lock().unwrap().clone();
    let a = ses('a');
    f.start(&a, "one", prompt(1, "acct1", "slowly"));
    wait(&marks, &f, "a mid-turn", || f.state(&a) == "working");
    *f.grant.lock().unwrap() = None;
    assert!(f.turn_reports(&a).is_empty(), "the grant went mid-turn");
    wait(&marks, &f, "its turn to end", || f.state(&a) == "done");
    assert_eq!(f.turn_reports(&a).len(), 1, "it finished");
    let pulls = f.pulls();
    wait(&marks, &f, "more pulls", || f.pulls() > pulls + 3);
    assert_eq!(f.state(&a), "done", "it isn't ended for having none");

    *f.grant.lock().unwrap() = good;
    f.queue(&a, prompt(2, "acct1", "remember plum"));
    wait(&marks, &f, "the follow-up", || f.turns(&a).len() == 2 && f.state(&a) == "done");

    *f.grant.lock().unwrap() = None;
    f.queue(&a, prompt(3, "acct1", "remember plum"));
    wait(&marks, &f, "a failed", || f.state(&a) == "failed");
    assert!(why_failed(&f, &a).starts_with("no_grant"), "{}", why_failed(&f, &a));
    assert_eq!(f.turns(&a).len(), 2, "{:?}", f.turns(&a));
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}

/// What a session's agent said in its block: everything in its transcript
/// but what it was told.
fn agent_said(d: &arugula_testkit::Daemon, block: u64) -> usize {
    transcript(d, block).iter().filter(|l| l.starts_with("agent:")).count()
}

/// A mention of session `of` by the name its block goes by, as control pushes
/// it over the relay.
fn mention(id: &str, of: &str, seq: i64, text: &str) -> Value {
    json!({ "t": "op", "id": id, "op": { "op": "agents.mention", "room": "ch_x", "room_name": "general",
        "seq": seq, "author": "Ada", "text": text, "session": format!("session-{}", of.replace('_', "-")) } })
}

/// A mention goes straight into a session's block, with no prompt from the
/// platform for its box to check. With a grant it runs. Once the grant's
/// gone it doesn't, though control approves the turn: what was queued goes,
/// and the card says why. The session isn't ended.
#[test]
fn a_mention_after_the_grant_went_starts_no_turn() {
    let Rig { _rt, f, marks, d, .. } = rig("grant-mention");
    let good = f.grant.lock().unwrap().clone();
    let a = ses('a');
    f.start(&a, "one", prompt(1, "acct1", "hello"));
    wait(&marks, &f, "a's first turn", || f.state(&a) == "done");
    let block = block_of(&f, &a);
    let answer = |id: &str| {
        f.said.lock().unwrap().iter().find(|v| v["t"] == "op.done" && v["id"] == id).map(|v| v["answer"].clone())
    };
    wait(&marks, &f, "the relay", || f.relay.lock().unwrap().is_some());

    // The control: with a grant, a mention is a turn.
    let before = agent_said(&d, block);
    f.relay(mention("m1", &a, 1, "hello from a mention"));
    wait(&marks, &f, "m1's answer", || answer("m1").is_some());
    assert_eq!(answer("m1").unwrap()["routed"]["step"], "named", "{:?}", answer("m1"));
    wait(&marks, &f, "m1's turn", || agent_said(&d, block) > before && f.state(&a) == "done");

    *f.grant.lock().unwrap() = None;
    let pulls = f.pulls();
    wait(&marks, &f, "a pull with none", || f.pulls() > pulls + 1);
    let before = agent_said(&d, block);
    f.relay(mention("m2", &a, 2, "hello from a late mention"));
    wait(&marks, &f, "m2's answer", || answer("m2").is_some());
    assert_eq!(answer("m2").unwrap()["routed"]["step"], "named", "it reached the block: {:?}", answer("m2"));
    let said = || f.of(&a).iter().filter_map(|(_, d)| d.error.clone()).collect::<Vec<_>>();
    wait(&marks, &f, "the card told why", || said().iter().any(|e| e.starts_with("no_grant")));
    wait(&marks, &f, "it back to done", || f.state(&a) == "done");
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(agent_said(&d, block), before, "the agent never had it: {:#?}", transcript(&d, block));
    assert_eq!(f.state(&a), "done", "the session stays");

    // A grant back: the next one runs, and the late one doesn't come with it.
    *f.grant.lock().unwrap() = good;
    let pulls = f.pulls();
    wait(&marks, &f, "a pull with it", || f.pulls() > pulls + 1);
    f.relay(mention("m3", &a, 3, "hello again"));
    wait(&marks, &f, "m3's turn", || agent_said(&d, block) > before && f.state(&a) == "done");
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}

/// An agent that wakes itself (a background task ended) comes through no
/// prompt. With the grant gone by then, the box stops the agent and says why,
/// and the session stays, its conversation kept for when there's a grant.
#[test]
fn an_agent_waking_itself_after_the_grant_went_is_stopped() {
    let Rig { _rt, f, marks, d, .. } = rig_with("grant-wake", &[("FAKE_ACP_NAME", "claude-agent-acp")]);
    let a = ses('a');
    f.start(&a, "one", prompt(1, "acct1", "hello"));
    wait(&marks, &f, "a's first turn", || f.state(&a) == "done");
    f.queue(&a, prompt(2, "acct1", "bg 12"));
    wait(&marks, &f, "a's background task's turn", || f.turns(&a).len() == 2 && f.state(&a) == "done");
    let good = f.grant.lock().unwrap().take();
    let block = block_of(&f, &a);
    let said = || f.of(&a).iter().filter_map(|(_, d)| d.error.clone()).collect::<Vec<_>>();
    wait(&marks, &f, "the turn it began stopped", || said().iter().any(|e| e.starts_with("no_grant")));
    wait(&marks, &f, "its agent gone", || d.raw("GET", &format!("/api/blocks/{block}"), None).0 == 404);
    assert_eq!(f.state(&a), "done");
    assert!(!f.moves(&a).iter().any(|(_, _, to)| to == "failed"), "it stays: {:?}", f.moves(&a));
    *f.grant.lock().unwrap() = good;
    f.queue(&a, prompt(3, "acct1", "remember plum"));
    wait(&marks, &f, "a reply, under a grant again", || f.turns(&a).len() == 3 && f.state(&a) == "done");
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}

/// A fix the ledger saved before a restart: with no pull answered yet, it
/// waits, however long control takes. Once one answers, it goes.
#[test]
fn a_saved_fix_waits_for_a_pull_after_a_restart() {
    let Rig { _rt, f, marks, mut d, state, .. } = rig("grant-restart");
    let a = ses('a');
    f.start(&a, "one", prompt(1, "acct1", "hello"));
    wait(&marks, &f, "a's first turn", || f.state(&a) == "done");
    let block = block_of(&f, &a);
    wait(&marks, &f, "reports sent", || f.of(&a).len() >= 2);
    d.stop();

    let ledger = state.join("work").join("sessions").join(format!("{a}.json"));
    let mut l: Value = serde_json::from_str(&std::fs::read_to_string(&ledger).unwrap()).unwrap();
    let base = l["turns_seen"].clone();
    l["turn"] = json!({ "prompts": [], "base": base, "sent": false, "at": 1, "fix": "remember plum" });
    std::fs::write(&ledger, serde_json::to_vec(&l).unwrap()).unwrap();

    f.pull_down.store(true, std::sync::atomic::Ordering::SeqCst);
    d.start();
    let told = || asked(&transcript(&d, block), "remember plum");
    wait(&marks, &f, "the pulls it can't get", || f.pulls() > 3);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(told(), 0, "no pull has answered: {:#?}", transcript(&d, block));

    f.pull_down.store(false, std::sync::atomic::Ordering::SeqCst);
    wait(&marks, &f, "the fix, after a pull", || told() == 1);
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}

/// A revoke saying `running stop` relayed to a box whose control then stops
/// answering: the agent goes anyway, on nothing but what the box holds.
#[test]
fn a_relayed_stop_ends_a_session_with_control_not_answering() {
    let Rig { _rt, f, marks, d, .. } = rig("grant-stall");
    let a = ses('a');
    f.start(&a, "busy", prompt(1, "acct1", "slowly"));
    wait(&marks, &f, "a mid-turn", || f.state(&a) == "working");
    wait(&marks, &f, "the relay", || f.relay.lock().unwrap().is_some());
    let block = block_of(&f, &a);
    f.stalled.store(true, std::sync::atomic::Ordering::SeqCst);
    let revoke = passkey_revoke(&f.delegation, Running::Stop, arugula_e2e::now_ms(), &f.root);
    let op = arugula_control_wire::forge::DaemonOp::RunRevoke(arugula_control_wire::runs::RunRevoke { revoke });
    f.relay(json!({ "t": "op", "id": "r1", "op": op }));
    wait(&marks, &f, "its block closed", || d.raw("GET", &format!("/api/blocks/{block}"), None).0 == 404);
    assert_eq!(f.state(&a), "working", "control hasn't heard: nothing waited for it");
    f.stalled.store(false, std::sync::atomic::Ordering::SeqCst);
    wait(&marks, &f, "the report, once control answers", || f.state(&a) == "failed");
    assert!(why_failed(&f, &a).contains("standing grant was revoked"), "{}", why_failed(&f, &a));
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}

/// `git`, for the daemon: a push waits while `hold` is there, with a helper
/// of its own running, and says who they are. Anything else is git.
fn slow_git(dir: &Path) -> String {
    let real = std::process::Command::new("sh").args(["-c", "command -v git"]).output().unwrap();
    let real = String::from_utf8(real.stdout).unwrap();
    std::fs::create_dir_all(dir).unwrap();
    let d = dir.display();
    std::fs::write(dir.join("hold"), "").unwrap();
    let script = format!(
        "#!/bin/sh\ncase \" $* \" in *\" push \"*)\n  sleep 600 &\n  c=$!\n  echo $c > {d}/helper.pid\n  echo $$ > {d}/push.pid\n  \
         while [ -e {d}/hold ]; do sleep 0.1; done\n  kill $c\n;; esac\nexec {} \"$@\"\n",
        real.trim()
    );
    let git = dir.join("git");
    std::fs::write(&git, script).unwrap();
    std::fs::set_permissions(&git, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    format!("{}:{}", dir.display(), std::env::var("PATH").unwrap_or_default())
}

/// Whether process `pid`, kept in `file`, runs (a zombie doesn't).
fn runs(file: &Path) -> bool {
    let pid = std::fs::read_to_string(file).unwrap();
    let out = std::process::Command::new("ps").args(["-o", "stat=", "-p", pid.trim()]).output().unwrap();
    let stat = String::from_utf8_lossy(&out.stdout);
    !stat.trim().is_empty() && !stat.trim().starts_with('Z')
}

/// `running stop` while the daemon pushes: the push and what it started are
/// killed, its token revoked, and nothing reaches the repo. `running finish`:
/// the push goes through, then the session ends.
#[test]
fn a_stop_stops_a_push_and_a_finish_lets_it_land() {
    let dir = std::env::temp_dir().join(format!("arugula-slow-git-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = slow_git(&dir);
    let Rig { _rt, f, marks, d, remote, .. } = rig_with("grant-push", &[("PATH", &path)]);
    let on_remote = || git(&remote, &["for-each-ref", "--format=%(refname)", "refs/heads/arugula"]);

    let a = ses('a');
    f.start(&a, "stopped", prompt(1, "acct1", "work README.md NOTES.md"));
    wait(&marks, &f, "a's push under way", || dir.join("push.pid").exists() && dir.join("helper.pid").exists());
    let (push, helper) = (dir.join("push.pid"), dir.join("helper.pid"));
    assert!(runs(&push) && runs(&helper));
    let tokens = f.pushes.lock().unwrap().len();
    assert!(tokens > 0, "it has its token");
    let stop = passkey_revoke(&f.delegation, Running::Stop, arugula_e2e::now_ms(), &f.root);
    f.revokes.lock().unwrap().push(stop);
    wait(&marks, &f, "a ended", || f.state(&a) == "failed");
    wait(&marks, &f, "the push killed", || !runs(&push));
    wait(&marks, &f, "its helper killed", || !runs(&helper));
    wait(&marks, &f, "its token revoked", || !f.revoked.lock().unwrap().is_empty());
    assert_eq!(on_remote(), "", "nothing reached the repo");

    // A newer grant, for the other half.
    std::fs::remove_file(&push).unwrap();
    std::fs::remove_file(&helper).unwrap();
    std::thread::sleep(Duration::from_millis(5));
    *f.grant.lock().unwrap() = Some(signed_grant(&f.delegation, &f.root, |_| {}));
    let b = ses('b');
    f.start(&b, "finished", prompt(2, "acct1", "work README.md NOTES.md"));
    wait(&marks, &f, "b's push under way", || push.exists() && helper.exists());
    let finish = passkey_revoke(&f.delegation, Running::Finish, arugula_e2e::now_ms(), &f.root);
    f.revokes.lock().unwrap().push(finish);
    let pulls = f.pulls();
    wait(&marks, &f, "the box to hear it", || f.pulls() > pulls + 2);
    assert_eq!(f.state(&b), "working", "its turn goes on");
    assert!(runs(&push), "and its push");
    std::fs::remove_file(dir.join("hold")).unwrap();
    wait(&marks, &f, "b ended with its turn", || f.state(&b) == "failed");
    let turn = f.turn_reports(&b);
    assert_eq!(turn.last().and_then(|t| t.pushed), Some(true), "{turn:?}");
    assert!(on_remote().contains(&format!("arugula/{}", &b[4..12])), "{}", on_remote());
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Replaced by a newer grant, even one that gives less, an older one is
/// refused once the box has seen the newer: a follow-up and a new session
/// both, though control lists the older again.
#[test]
fn a_grant_older_than_one_the_box_saw_is_refused() {
    let Rig { _rt, f, marks, d, .. } = rig("grant-older");
    let old = f.grant.lock().unwrap().clone();
    let a = ses('a');
    f.start(&a, "one", prompt(1, "acct1", "hello"));
    wait(&marks, &f, "a's first turn", || f.state(&a) == "done");

    std::thread::sleep(Duration::from_millis(5));
    *f.grant.lock().unwrap() = Some(signed_grant(&f.delegation, &f.root, |g| g.caps = vec!["runs.start".into()]));
    let pulls = f.pulls();
    wait(&marks, &f, "the box to see it", || f.pulls() > pulls + 2);
    assert_eq!(f.state(&a), "done");

    *f.grant.lock().unwrap() = old;
    f.queue(&a, prompt(2, "acct1", "remember plum"));
    wait(&marks, &f, "a's follow-up refused", || f.state(&a) == "failed");
    assert!(why_failed(&f, &a).starts_with("grant_superseded"), "{}", why_failed(&f, &a));
    assert_eq!(f.turns(&a).len(), 1, "{:?}", f.turns(&a));
    let b = ses('b');
    f.start(&b, "two", prompt(3, "acct1", "hello"));
    wait(&marks, &f, "b refused", || f.state(&b) == "failed");
    assert!(why_failed(&f, &b).starts_with("grant_superseded"), "{}", why_failed(&f, &b));
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}

/// Grants as production's are: a v2 by an owner's passkey, checked against
/// the log the box pinned, for a session's first turn and its follow-up. A
/// non-owner's, a key the log doesn't have, an origin the box didn't pin and
/// a passkey the carried log says was removed are refused. A v3 revoke, by
/// passkey, ends a session mid-turn and refuses the next.
#[test]
fn a_session_runs_under_a_passkey_grant() {
    let Rig { _rt, f, marks, d, .. } = rig("grant-passkey");
    let set = |g: ProjectGrant| *f.grant.lock().unwrap() = Some(g);
    let stranger = DeviceKeys::generate();

    let refused = [
        ('b', f.passkey_grant("someone", &stranger, "pk"), None, "grant_not_an_owner"),
        ('c', f.passkey_grant("acct1", &stranger, "pk"), None, "grant_passkey"),
        (
            'd',
            {
                let now = arugula_e2e::now_ms();
                let mut g = ProjectGrant::v2(&f.delegation, "acct1", now, now + 86_400_000);
                g.passkey = Some(passkey_over(&f.root, "pk", &g.passkey_challenge(), "https://elsewhere.test"));
                g
            },
            None,
            "grant_passkey",
        ),
        (
            'e',
            f.passkey_grant("acct1", &f.root, "pk"),
            {
                let mut log = f.passkey_log();
                let gone = log.events[0].removal(arugula_e2e::now_ms() - 1, "reset").placed_after(log.events.last());
                log.events.push(gone);
                Some(log)
            },
            "grant_passkey",
        ),
    ];
    for (n, g, carried, code) in refused {
        set(g);
        *f.carried.lock().unwrap() = carried;
        let s = ses(n);
        f.start(&s, "refused", prompt(1, "acct1", "hello"));
        wait(&marks, &f, code, || f.state(&s) == "failed");
        assert!(why_failed(&f, &s).starts_with(code), "{n}: {}", why_failed(&f, &s));
        assert!(f.turns(&s).is_empty(), "{n}");
        // Off its list, as the platform does a failed one.
        f.stop(&s);
    }
    *f.carried.lock().unwrap() = Some(f.passkey_log());

    std::thread::sleep(Duration::from_millis(5));
    set(f.passkey_grant("acct1", &f.root, "pk"));
    let a = ses('a');
    f.start(&a, "good", prompt(2, "acct1", "hello"));
    wait(&marks, &f, "a's first turn", || f.state(&a) == "done");
    f.queue(&a, prompt(3, "acct1", "slowly"));
    wait(&marks, &f, "a's follow-up, mid-turn", || f.turns(&a).len() == 2 && f.state(&a) == "working");

    let mut revoke = GrantRevoke::v3(PROJECT, &f.delegation.id(), Running::Stop, arugula_e2e::now_ms(), "acct1");
    revoke.passkey = Some(passkey_over(&f.root, "pk", &revoke.passkey_challenge(), "https://c.test"));
    f.revokes.lock().unwrap().push(revoke);
    wait(&marks, &f, "a ended", || f.state(&a) == "failed");
    assert_eq!(f.turn_reports(&a).len(), 1, "cut off mid-turn");
    let z = ses('f');
    f.start(&z, "after", prompt(4, "acct1", "hello"));
    wait(&marks, &f, "the next refused", || f.state(&z) == "failed");
    assert!(why_failed(&f, &z).starts_with("grant_revoked"), "{}", why_failed(&f, &z));
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}

/// A grant signed with a passkey the box hasn't pinned yet, as when an owner
/// adds one to sign with. While a refresh can't get through the session
/// waits, queued, and doesn't fail; once one does it runs. A passkey a
/// refresh that got through still doesn't have fails it.
#[test]
fn a_new_passkey_waits_for_a_refresh_and_only_a_good_one_refuses() {
    let Rig { _rt, f, marks, d, .. } = rig("grant-refresh");
    let (added, never) = (DeviceKeys::generate(), DeviceKeys::generate());
    wait(&marks, &f, "the box enrolled", || f.enrolled.lock().unwrap().is_some());

    f.trust_down.store(true, std::sync::atomic::Ordering::SeqCst);
    let log = f.log_with(&[("pk2", &added)]);
    if let Some((e, _)) = f.enrolled.lock().unwrap().as_mut() {
        e.passkey_logs = Some([("acct1".to_owned(), log.clone())].into());
    }
    *f.grant.lock().unwrap() = Some(f.passkey_grant("acct1", &added, "pk2"));
    *f.carried.lock().unwrap() = Some(log);
    let a = ses('a');
    f.start(&a, "new-key", prompt(1, "acct1", "hello"));
    let at = std::time::Instant::now();
    wait(&marks, &f, "a refresh's wait to pass", || {
        std::fs::read_to_string(marks.join("arugulad.log")).unwrap_or_default().contains("waits for a refresh")
    });
    assert!(at.elapsed() >= Duration::from_secs(5), "it gave the refresh its time");
    assert_eq!(f.state(&a), "queued", "it waits: {:?}", f.moves(&a));
    assert!(f.turns(&a).is_empty());

    f.trust_down.store(false, std::sync::atomic::Ordering::SeqCst);
    wait(&marks, &f, "a's turn, after a refresh", || f.state(&a) == "done");

    std::thread::sleep(Duration::from_millis(5));
    *f.grant.lock().unwrap() = Some(f.passkey_grant("acct1", &never, "pk3"));
    let b = ses('b');
    f.start(&b, "unknown-key", prompt(2, "acct1", "hello"));
    wait(&marks, &f, "b refused", || f.state(&b) == "failed");
    assert!(why_failed(&f, &b).starts_with("grant_passkey"), "{}", why_failed(&f, &b));
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}

/// An agent wakes itself while its grant can't be checked: one signed with a
/// passkey this box hasn't pinned, and a refresh that can't get through. The
/// turn doesn't become the session's: its agent goes, the card says why. Once
/// a refresh gets through, a reply opens it again.
#[test]
fn a_self_started_turn_that_cant_be_checked_is_stopped() {
    let Rig { _rt, f, marks, d, .. } = rig_with("grant-wake-wait", &[("FAKE_ACP_NAME", "claude-agent-acp")]);
    let added = DeviceKeys::generate();
    let a = ses('a');
    f.start(&a, "one", prompt(1, "acct1", "hello"));
    wait(&marks, &f, "a's first turn", || f.state(&a) == "done");
    f.queue(&a, prompt(2, "acct1", "bg 12"));
    wait(&marks, &f, "the background task's turn", || f.turns(&a).len() == 2 && f.state(&a) == "done");
    let block = block_of(&f, &a);
    let before = f.moves(&a).len();

    f.trust_down.store(true, std::sync::atomic::Ordering::SeqCst);
    let log = f.log_with(&[("pk2", &added)]);
    if let Some((e, _)) = f.enrolled.lock().unwrap().as_mut() {
        e.passkey_logs = Some([("acct1".to_owned(), log.clone())].into());
    }
    *f.carried.lock().unwrap() = Some(log);
    *f.grant.lock().unwrap() = Some(f.passkey_grant("acct1", &added, "pk2"));
    let said = || f.of(&a).iter().filter_map(|(_, d)| d.error.clone()).collect::<Vec<_>>();
    wait(&marks, &f, "its agent gone", || d.raw("GET", &format!("/api/blocks/{block}"), None).0 == 404);
    wait(&marks, &f, "the card told why", || said().iter().any(|e| e.starts_with("grant_passkey")));
    assert_eq!(f.moves(&a).len(), before, "it never became the session's turn: {:?}", f.moves(&a));
    assert_eq!(f.state(&a), "done");

    f.trust_down.store(false, std::sync::atomic::Ordering::SeqCst);
    f.queue(&a, prompt(3, "acct1", "remember plum"));
    wait(&marks, &f, "a reply, once it can be checked", || f.turns(&a).len() == 3 && f.state(&a) == "done");
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}

/// An agent wakes itself while the box follows another turn, in its finish
/// step: stopped there, with that step still running.
#[test]
fn a_self_started_turn_during_a_finish_step_is_stopped() {
    let Rig { _rt, f, marks, d, .. } = rig_with("grant-wake-finish", &[("FAKE_ACP_NAME", "claude-agent-acp")]);
    let slow = marks.join("slow-finish");
    let step = FinishStep { command: format!("[ -e {} ] && sleep 25; true", slow.display()), timeout_s: 0 };
    let a = ses('a');
    f.start_with(&a, "one", prompt(1, "acct1", "hello"), Some(step));
    wait(&marks, &f, "a's first turn", || f.state(&a) == "done");
    let block = block_of(&f, &a);
    std::fs::write(&slow, "").unwrap();
    f.queue(&a, prompt(2, "acct1", "bg 8"));
    wait(&marks, &f, "the turn's start", || f.turns(&a).len() == 2);
    *f.grant.lock().unwrap() = None;
    wait(&marks, &f, "its agent gone", || d.raw("GET", &format!("/api/blocks/{block}"), None).0 == 404);
    assert_eq!(f.turn_reports(&a).len(), 1, "the finish step still runs: {:?}", f.moves(&a));
    let said = || f.of(&a).iter().filter_map(|(_, d)| d.error.clone()).collect::<Vec<_>>();
    wait(&marks, &f, "the card told why", || said().iter().any(|e| e.starts_with("no_grant")));
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}

/// With control not answering, an agent that wakes itself with its grant gone
/// is stopped all the same: nothing waits for a report, and its transcript goes
/// after. The report comes once control answers.
#[test]
fn a_self_started_turn_is_stopped_with_control_not_answering() {
    let Rig { _rt, f, marks, d, .. } = rig_with("grant-wake-stall", &[("FAKE_ACP_NAME", "claude-agent-acp")]);
    let a = ses('a');
    f.start(&a, "one", prompt(1, "acct1", "hello"));
    wait(&marks, &f, "a's first turn", || f.state(&a) == "done");
    f.queue(&a, prompt(2, "acct1", "bg 12"));
    wait(&marks, &f, "the background task's turn", || f.turns(&a).len() == 2 && f.state(&a) == "done");
    let block = block_of(&f, &a);
    *f.grant.lock().unwrap() = None;
    let pulls = f.pulls();
    wait(&marks, &f, "a pull with none", || f.pulls() > pulls + 1);
    f.stalled.store(true, std::sync::atomic::Ordering::SeqCst);
    let reports = f.reports.lock().unwrap().len();
    wait(&marks, &f, "its agent gone", || d.raw("GET", &format!("/api/blocks/{block}"), None).0 == 404);
    assert_eq!(f.reports.lock().unwrap().len(), reports, "control has heard nothing");
    f.stalled.store(false, std::sync::atomic::Ordering::SeqCst);
    let said = || f.of(&a).iter().filter_map(|(_, d)| d.error.clone()).collect::<Vec<_>>();
    wait(&marks, &f, "the card told why", || said().iter().any(|e| e.starts_with("no_grant")));
    wait(&marks, &f, "its transcript archived", || f.transcripts.lock().unwrap().iter().any(|t| t["block"] == block));
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}

/// A session recorded as ended, its cleanup not finished when the daemon
/// stopped: a restart finishes it, its restored block closed and its slot's
/// files gone, and says it's done. One from before cleanup was kept track of
/// isn't touched: its slot may be another session's by now.
#[test]
fn a_restart_finishes_what_an_ended_session_left() {
    let Rig { _rt, f, marks, homes, mut d, state, .. } = rig("grant-cleanup");
    let (a, b) = (ses('a'), ses('b'));
    f.start(&a, "one", prompt(1, "acct1", "hello"));
    wait(&marks, &f, "a's first turn", || f.state(&a) == "done");
    f.start(&b, "two", prompt(2, "acct1", "hello"));
    wait(&marks, &f, "b's first turn", || f.state(&b) == "done");
    let block = block_of(&f, &a);
    let (home_a, home_b) = (homes.join("ses1"), homes.join("ses2"));
    let (co_a, co_b) = (home_a.join("work").join(&a), home_b.join("work").join(&b));
    assert!(co_a.exists() && co_b.exists());
    d.stop();

    let ledger = |id: &str| state.join("work").join("sessions").join(format!("{id}.json"));
    let edit = |id: &str, owed: bool| {
        let mut l: Value = serde_json::from_str(&std::fs::read_to_string(ledger(id)).unwrap()).unwrap();
        l["ended"] = json!("stopped: the project's standing grant was revoked");
        if owed {
            l["cleanup_owed"] = json!(true);
        }
        std::fs::write(ledger(id), serde_json::to_vec(&l).unwrap()).unwrap();
    };
    edit(&a, true);
    edit(&b, false);
    f.stop(&a);
    f.stop(&b);
    d.start();

    wait(&marks, &f, "its checkout gone", || !co_a.exists());
    assert_eq!(d.raw("GET", &format!("/api/blocks/{block}"), None).0, 404, "its restored block closed");
    wait(&marks, &f, "the ledger says it's done", || {
        let l: Value = serde_json::from_str(&std::fs::read_to_string(ledger(&a)).unwrap()).unwrap();
        l.get("cleanup_owed").is_none()
    });
    assert!(co_b.exists(), "the one that didn't owe any is left alone");
    drop(d);
    let _ = std::fs::remove_dir_all(&marks);
}
