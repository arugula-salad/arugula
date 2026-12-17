//! A call's transcriber (Arugula #1922): with the `call-transcriber` flag
//! on and `uv` here, the daemon lists the calls' ops when it connects; asked
//! `calls.transcribe`, it gets the transcriber's token from control with its
//! own credential, hands the worker only that, and posts what the worker
//! heard as batches, a pause at once, and a last one when it leaves. Once
//! everyone has left, control answers that one with the call's transcript,
//! and the daemon posts its summary (Arugula #1923, with the fake model). Against
//! a fake control and a fake `uv` that stands in for the Python worker; the
//! worker itself is tested by hand against a local LiveKit (its docs say
//! how), and control's side in the cloud's `chat_calls_tests`. Turning the
//! flag on or off lists or drops the ops without a reconnect (Arugula #2025).
//! A call cut off by the daemon restarting gets its summary once it's back,
//! and only once (Arugula #2173).

use std::{
    os::unix::fs::PermissionsExt,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use arugula_e2e::{Cert, DeviceKeys, Kind};
use arugula_testkit::arugulad;
use axum::{
    Json, Router,
    extract::{
        Path, State,
        ws::{Message, WebSocketUpgrade},
    },
    response::Response,
    routing::{get, post},
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};

#[derive(Clone, Default)]
struct Fake {
    url: Arc<Mutex<String>>,
    /// What the daemon said on its relay socket.
    said: Arc<Mutex<Vec<Value>>>,
    /// The token asks, and the transcript batches, by room.
    tokens: Arc<Mutex<Vec<(String, Value)>>>,
    batches: Arc<Mutex<Vec<(String, Value)>>>,
    summaries: Arc<Mutex<Vec<(String, Value)>>>,
    /// How often the daemon dialled the relay.
    dials: Arc<AtomicUsize>,
    /// Only listen: never ask it to transcribe.
    quiet: Arc<AtomicBool>,
    /// What it asked of `call/summaries` (Arugula #2173).
    catch_ups: Arc<Mutex<Vec<Value>>>,
}

async fn about(State(f): State<Fake>) -> Json<Value> {
    let url = f.url.lock().unwrap().clone();
    Json(json!({ "control": true, "daemon_auth": 2, "url": url }))
}

/// Once the daemon lists `calls.transcribe`, ask it to transcribe a call.
async fn dial(State(f): State<Fake>, up: WebSocketUpgrade) -> Response {
    f.dials.fetch_add(1, Ordering::SeqCst);
    up.on_upgrade(move |ws| async move {
        let (mut tx, mut rx) = ws.split();
        while let Some(Ok(m)) = rx.next().await {
            let Message::Text(t) = m else { continue };
            let Ok(v) = serde_json::from_str::<Value>(t.as_str()) else { continue };
            let knows =
                v["t"] == "ops" && v["ops"].as_array().is_some_and(|o| o.iter().any(|x| x == "calls.transcribe"));
            f.said.lock().unwrap().push(v);
            if knows && !f.quiet.load(Ordering::SeqCst) {
                let ask = json!({ "t": "op", "id": "t1", "op": { "op": "calls.transcribe", "room": "ch_general",
                    "lease": "cwk_1", "hint": ["Jake"] } });
                let _ = tx.send(Message::Text(ask.to_string().into())).await;
            }
        }
    })
}

async fn token(State(f): State<Fake>, Path(room): Path<String>, Json(b): Json<Value>) -> Json<Value> {
    f.tokens.lock().unwrap().push((room, b));
    Json(json!({ "url": "wss://lk.test", "room": "arugula-x", "token": "lk-token", "identity": "transcriber:m:00",
        "name": "Transcript · m", "expires_at": 1, "transcribed": true }))
}

/// The call's transcript, as control gives it with a summary's ticket.
fn call_items() -> Vec<Value> {
    let line = |n: u64, name: &str, text: &str| {
        json!({ "kind": "line", "speaker": { "kind": "account", "id": name }, "name": name, "text": text,
            "at": n * 1000, "end": n * 1000 + 500 })
    };
    let mut items = vec![
        line(1, "Jake", "Ship it Thursday."),
        line(2, "Ada", "So we decided to ship it Thursday."),
        line(3, "Jake", "Ada, file an issue to write the release notes."),
    ];
    items.extend((4..12).map(|n| line(n, "Ada", "Right.")));
    items
}

async fn transcript(State(f): State<Fake>, Path(room): Path<String>, Json(b): Json<Value>) -> Json<Value> {
    let ended = b["ended"] == true;
    f.batches.lock().unwrap().push((room, b));
    let mut posted = json!({ "seq": 1, "mentions": [], "unreached": [], "pushed": [] });
    if ended {
        posted["call_summary"] = json!({ "ticket": "cst_1", "from": 1, "to": 2, "items": call_items() });
    }
    Json(posted)
}

/// `call/summaries` (Arugula #2173): a call in `ch_general` with posts and
/// no summary is still on while the daemon transcribes it, and over once
/// it doesn't. Its ticket is given every time, as control gives one again
/// that ran out unused: the daemon mustn't summarise it twice.
async fn catch_up(State(f): State<Fake>, Json(b): Json<Value>) -> Json<Value> {
    f.catch_ups.lock().unwrap().push(b.clone());
    let on = b["transcribing"].as_array().is_some_and(|r| r.iter().any(|r| r == "ch_general"));
    if f.batches.lock().unwrap().is_empty() {
        return Json(json!({ "calls": [] }));
    }
    if on {
        return Json(json!({ "calls": [], "waiting": ["ch_general"] }));
    }
    Json(json!({ "calls": [{ "room": "ch_general",
        "ticket": { "ticket": "cst_9", "from": 1, "to": 1, "items": call_items() } }] }))
}

async fn summary(State(f): State<Fake>, Path(room): Path<String>, Json(b): Json<Value>) -> Json<Value> {
    f.summaries.lock().unwrap().push((room, b));
    Json(json!({ "seq": 3, "mentions": [], "unreached": [], "pushed": [] }))
}

fn serve(rt: &tokio::runtime::Runtime, f: Fake) -> String {
    rt.block_on(async {
        let app = Router::new()
            .route("/control.json", get(about))
            .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
            .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
            .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
            .route("/api/daemon/access", post(|| async { Json(json!({})) }))
            .route("/api/relay/dial", get(dial))
            .route("/api/daemon/chat/rooms/{room}/call/transcriber", post(token))
            .route("/api/daemon/chat/rooms/{room}/call/transcript", post(transcript))
            .route("/api/daemon/chat/rooms/{room}/call/summary", post(summary))
            .route("/api/daemon/chat/call/summaries", post(catch_up))
            .with_state(f.clone());
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        *f.url.lock().unwrap() = at.clone();
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        at
    })
}

fn enroll(state: &std::path::Path, control: &str) {
    let keys = DeviceKeys::load_or_create(&state.join("daemon.key")).unwrap();
    let mut cert = Cert::new(&keys, "a1", Kind::Daemon, "test");
    cert.sign_with(&keys);
    let saved =
        json!({ "url": control, "trust": { "account": "a1", "root": keys.id() }, "cert": cert, "login": "jake" });
    std::fs::write(state.join("control.json"), saved.to_string()).unwrap();
}

/// A `uv` that is the worker: it keeps the join it was told, hears a line
/// and a pause, and leaves. Asked to `warm` (Arugula #2281), it keeps the
/// cache it was given and goes.
fn uv(dir: &std::path::Path) -> String {
    uv_saying(dir, "sleep 1\necho '{\"type\":\"leaving\",\"why\":\"empty\"}'")
}

/// A `uv` that is the worker, which hears a line and a pause and then
/// does `then`.
fn uv_saying(dir: &std::path::Path, then: &str) -> String {
    std::fs::create_dir_all(dir).unwrap();
    let uv = dir.join("uv");
    let script = format!(
        r#"#!/bin/sh
case "$*" in *" warm") printf '%s\n' "$UV_CACHE_DIR" > "{0}/warmed"; exit 0;; esac
read join
printf '%s\n' "$join" > "{0}/join.json"
echo '{{"type":"joined"}}'
echo '{{"type":"people","people":[]}}'
echo '{{"type":"item","item":{{"kind":"line","speaker":{{"kind":"account","id":"a1"}},"name":"Jake","text":"Ship it Thursday.","at":1,"end":2}}}}'
echo '{{"type":"item","item":{{"kind":"paused","by":{{"kind":"account","id":"a1"}},"name":"Jake","at":3}}}}'
{1}
"#,
        dir.display(),
        then
    );
    std::fs::write(&uv, script).unwrap();
    std::fs::set_permissions(&uv, std::fs::Permissions::from_mode(0o755)).unwrap();
    format!("{}:{}", dir.display(), std::env::var("PATH").unwrap_or_default())
}

#[test]
fn a_machine_transcribes_a_call_when_control_asks() {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let f = Fake::default();
    let url = serve(&rt, f.clone());
    let mut d = arugulad!("calltranscriber")
        .no_provider()
        .no_tailscale()
        .env_remove("E2E_ENV_SCRUBBED")
        .args(["--direct-url", "http://127.0.0.1:0"])
        .wait_secs(30)
        .start();
    d.stop();
    let bin = d.state.join("bin");
    d.set_env("PATH", uv(&bin));
    d.set_env("ARUGULA_TRANSCRIBER_STT", "fake");
    d.set_env("ARUGULA_SUMMARY_LLM", "fake");
    arugula_proto::flags::set(&d.state, arugula_proto::flags::CALL_TRANSCRIBER, true).unwrap();
    enroll(&d.state, &url);
    d.start();

    // Arugula #2281: the worker is built and warmed as the daemon starts,
    // under a `uv` cache of its own in the daemon's state.
    d.wait_for("the worker warmed", || bin.join("warmed").exists());
    let warmed = std::fs::read_to_string(bin.join("warmed")).unwrap();
    assert_eq!(std::path::Path::new(warmed.trim()), d.state.join("calls").join("uv"));

    d.wait_for("its last batch", || f.batches.lock().unwrap().iter().any(|(_, b)| b["last"] == true));
    let answer = f.said.lock().unwrap().iter().find(|v| v["t"] == "op.done" && v["id"] == "t1").cloned().unwrap();
    assert_eq!(answer["answer"], json!({ "answer": "done", "url": null }), "{answer}");

    // Its token, asked under the lease with the machine's credential, and
    // only the token handed on.
    assert_eq!(f.tokens.lock().unwrap().clone(), [("ch_general".to_owned(), json!({ "lease": "cwk_1" }))]);
    let join: Value = serde_json::from_str(&std::fs::read_to_string(bin.join("join.json")).unwrap()).unwrap();
    assert_eq!(
        join,
        json!({ "type": "join", "url": "wss://lk.test", "token": "lk-token", "hint": ["Jake"], "paused": null,
            "stt": "fake" })
    );

    // The pause posts at once, with the line before it; leaving posts the
    // last, which ends the lease.
    let batches = f.batches.lock().unwrap().clone();
    assert_eq!(batches.len(), 2, "{batches:?}");
    assert_eq!(batches[0].0, "ch_general");
    // Each batch with items carries its key, a hash of them (Arugula #2152).
    let mut first = batches[0].1.clone();
    let key = first.as_object_mut().unwrap().remove("key").unwrap();
    assert!(key.as_str().is_some_and(|k| k.len() == 64 && k.chars().all(|c| c.is_ascii_hexdigit())), "{key}");
    assert_eq!(
        first,
        json!({ "lease": "cwk_1", "items": [
            { "kind": "line", "speaker": { "kind": "account", "id": "a1" }, "name": "Jake",
              "text": "Ship it Thursday.", "at": 1, "end": 2 },
            { "kind": "paused", "by": { "kind": "account", "id": "a1" }, "name": "Jake", "at": 3 },
        ] })
    );
    // It left because everyone had: the call is over.
    assert_eq!(batches[1].1, json!({ "lease": "cwk_1", "items": [], "last": true, "ended": true }));

    // Control's answer carried the call's transcript, and the daemon posts
    // its summary under the ticket, with a proposal nobody has made yet.
    d.wait_for("its summary", || !f.summaries.lock().unwrap().is_empty());
    let (room, posted) = f.summaries.lock().unwrap()[0].clone();
    assert_eq!(room, "ch_general");
    assert_eq!(posted["ticket"], "cst_1");
    let s = &posted["summary"];
    assert_eq!(s["people"], json!(["Jake", "Ada"]));
    assert_eq!(s["decisions"], json!([{ "text": "So we decided to ship it Thursday.", "at": 2000 }]));
    assert_eq!(
        s["proposals"],
        json!([{ "id": "p1", "kind": "issue", "title": "write the release notes",
            "body": "Ada, file an issue to write the release notes.", "said_by": "Jake", "at": 3000 }])
    );
}

/// A `uv` whose worker, asked to `warm`, keeps its pid in `warm.pid` and
/// runs `then` in its place.
fn uv_warming(dir: &std::path::Path, then: &str) -> String {
    std::fs::create_dir_all(dir).unwrap();
    let uv = dir.join("uv");
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in *\" warm\") echo $$ > \"{0}/warm.pid\"; exec {1};; esac\nexit 1\n",
        dir.display(),
        then
    );
    std::fs::write(&uv, script).unwrap();
    std::fs::set_permissions(&uv, std::fs::Permissions::from_mode(0o755)).unwrap();
    format!("{}:{}", dir.display(), std::env::var("PATH").unwrap_or_default())
}

/// A daemon with the flag on and a `uv`, its worker warming as `then`.
fn warming(name: &str, then: &str) -> (arugula_testkit::Daemon, std::path::PathBuf) {
    let mut d = arugulad!(name).no_provider().no_tailscale().env_remove("E2E_ENV_SCRUBBED").start();
    d.stop();
    let bin = d.state.join("bin");
    d.set_env("PATH", uv_warming(&bin, then));
    arugula_proto::flags::set(&d.state, arugula_proto::flags::CALL_TRANSCRIBER, true).unwrap();
    (d, bin)
}

/// The warming worker's pid, once it's running.
fn warm_pid(d: &arugula_testkit::Daemon, bin: &std::path::Path) -> nix::unistd::Pid {
    let at = bin.join("warm.pid");
    d.wait_for("the worker warming", || std::fs::read_to_string(&at).is_ok_and(|p| p.ends_with('\n')));
    nix::unistd::Pid::from_raw(std::fs::read_to_string(&at).unwrap().trim().parse().unwrap())
}

/// Arugula #2374: SIGKILLed, the daemon takes its worker with it: the
/// worker's stdin closes, and it exits on that, as `transcriber.py` does.
#[test]
fn a_killed_daemons_worker_goes_with_it() {
    let (mut d, bin) = warming("callworkerstdin", "cat >/dev/null");
    d.start();
    let pid = warm_pid(&d, &bin);
    // While the daemon runs, it holds the worker's stdin open.
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(nix::sys::signal::kill(pid, None).is_ok(), "the worker's stdin closed with its daemon running");
    d.kill();
    d.wait_for("the worker gone", || nix::sys::signal::kill(pid, None).is_err());
}

/// Arugula #2374: on Linux the worker's `uv` is killed with the daemon too,
/// though it never reads its stdin (it's building the packages).
#[cfg(target_os = "linux")]
#[test]
fn a_killed_daemons_uv_goes_with_it() {
    let (mut d, bin) = warming("callworkerpdeath", "sleep 600");
    d.start();
    let pid = warm_pid(&d, &bin);
    d.kill();
    d.wait_for("the worker gone", || nix::sys::signal::kill(pid, None).is_err());
}

/// Arugula #2374: a daemon an e2e run started doesn't warm the worker,
/// which would fetch its packages into each run's state dir.
#[test]
fn an_e2e_daemon_does_not_warm_the_worker() {
    let (mut d, bin) = warming("callworkere2e", "true");
    d.set_env("E2E_ENV_SCRUBBED", "1");
    d.start();
    let log = d.state.join("daemon.log");
    d.wait_for("it says why", || {
        std::fs::read_to_string(&log).is_ok_and(|l| l.contains("not warmed: an e2e run started this daemon"))
    });
    assert!(!bin.join("warm.pid").exists());
}

/// Arugula #2025: the flag turned on in Developer settings lists the calls'
/// ops to control at once, and turned off with `arugulad flags` (which
/// writes the file, not asking the daemon) drops them, on the same socket.
#[test]
fn turning_the_flag_on_and_off_tells_control_without_a_reconnect() {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let f = Fake { quiet: Arc::new(AtomicBool::new(true)), ..Fake::default() };
    let url = serve(&rt, f.clone());
    let mut d = arugulad!("callopsflag")
        .no_provider()
        .no_tailscale()
        .args(["--direct-url", "http://127.0.0.1:0"])
        .wait_secs(30)
        .start();
    d.stop();
    let bin = d.state.join("bin");
    d.set_env("PATH", uv(&bin));
    enroll(&d.state, &url);
    d.start();

    // Each ops list it sent: whether it named `calls.transcribe`.
    let lists = || -> Vec<bool> {
        let said = f.said.lock().unwrap();
        let ops = said.iter().filter(|v| v["t"] == "ops");
        ops.map(|v| v["ops"].as_array().unwrap().iter().any(|o| o == "calls.transcribe")).collect()
    };
    d.wait_for("its ops", || !lists().is_empty());
    assert_eq!(lists(), [false]);

    let on = d.put("/api/flags/call-transcriber", json!({ "on": true }));
    assert_eq!(on["on"], true, "{on}");
    d.wait_for("calls.transcribe listed", || lists().last() == Some(&true));
    let ops = f.said.lock().unwrap().iter().rev().find(|v| v["t"] == "ops").cloned().unwrap();
    assert!(ops["ops"].as_array().unwrap().iter().any(|o| o == "calls.stop"), "{ops}");

    arugula_proto::flags::set(&d.state, arugula_proto::flags::CALL_TRANSCRIBER, false).unwrap();
    d.wait_for("calls.transcribe dropped", || lists().last() == Some(&false));

    assert_eq!(lists(), [false, true, false], "sent only when it changed");
    assert_eq!(f.dials.load(Ordering::SeqCst), 1, "one connection throughout");
}

/// Arugula #2173: the daemon restarts mid-call (an update, say), so its
/// worker never says the call ended and no summary is asked for. Once it's
/// back it asks control for the calls it transcribed that ended with none,
/// and posts that one's summary; started again, it posts none.
#[test]
fn a_call_cut_off_by_a_restart_gets_one_summary_after() {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let f = Fake::default();
    let url = serve(&rt, f.clone());
    let mut d = arugulad!("callcatchup")
        .no_provider()
        .no_tailscale()
        .args(["--direct-url", "http://127.0.0.1:0"])
        .wait_secs(30)
        .start();
    d.stop();
    let bin = d.state.join("bin");
    // The worker hears a line and a pause, then stays on the call.
    d.set_env("PATH", uv_saying(&bin, "sleep 30"));
    d.set_env("ARUGULA_TRANSCRIBER_STT", "fake");
    d.set_env("ARUGULA_SUMMARY_LLM", "fake");
    d.set_env("ARUGULA_CALL_SUMMARIES_AFTER_MS", "200");
    arugula_proto::flags::set(&d.state, arugula_proto::flags::CALL_TRANSCRIBER, true).unwrap();
    enroll(&d.state, &url);
    d.start();

    // Mid-call: it posted what it heard, and its call is still on.
    d.wait_for("its first batch", || !f.batches.lock().unwrap().is_empty());
    d.stop();
    let batches = f.batches.lock().unwrap().clone();
    assert!(batches.iter().all(|(_, b)| b["last"] != true), "it never said it left: {batches:?}");
    assert!(f.summaries.lock().unwrap().is_empty());

    // Back, and not asked to transcribe again: it asks for what it missed,
    // transcribing nothing now, and posts the call's summary under its ticket.
    f.quiet.store(true, Ordering::SeqCst);
    let asked = f.catch_ups.lock().unwrap().len();
    d.start();
    d.wait_for("its summary", || !f.summaries.lock().unwrap().is_empty());
    let ups = f.catch_ups.lock().unwrap().clone();
    assert_eq!(ups[asked..].first(), Some(&json!({})), "{ups:?}");
    let (room, posted) = f.summaries.lock().unwrap()[0].clone();
    assert_eq!(room, "ch_general");
    assert_eq!(posted["ticket"], "cst_9");
    assert_eq!(posted["summary"]["people"], json!(["Jake", "Ada"]));

    // Started again, control gives the same call's ticket: summarised here
    // already, it posts nothing.
    d.stop();
    let asked = f.catch_ups.lock().unwrap().len();
    d.start();
    d.wait_for("it asks again", || f.catch_ups.lock().unwrap().len() > asked);
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert_eq!(f.summaries.lock().unwrap().len(), 1, "one summary, whatever control gives");
}
