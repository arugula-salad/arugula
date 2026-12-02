//! A closing session lets go of its rows (Arugula #1691): when a named
//! session's pane closes, the daemon tells control the session's name
//! (`POST /api/daemon/session-holds/release`), and control clears its holds.
//! An unnamed session has none to release, and a control without the route
//! (404) doesn't fail the close. Against a fake control; a machine that
//! joined it.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use crate::agentd::Daemon;
use arugula_control_wire::boards::AGENT_SESSION_HOLDS_RELEASE;
use axum::http::StatusCode;
use serde_json::{Value, json};

/// A fake control: the bodies of the releases it was asked, and what it
/// answers them (a 404 while `old`, as a control from before the route).
#[derive(Clone, Default)]
struct FakeControl {
    told: Arc<Mutex<Vec<Value>>>,
    old: Arc<std::sync::atomic::AtomicBool>,
}

async fn fake_control(f: FakeControl) -> String {
    use axum::{
        Json, Router,
        extract::State,
        response::IntoResponse,
        routing::{get, post},
    };
    async fn release(State(f): State<FakeControl>, Json(b): Json<Value>) -> axum::response::Response {
        f.told.lock().unwrap().push(b);
        if f.old.load(std::sync::atomic::Ordering::SeqCst) {
            return StatusCode::NOT_FOUND.into_response();
        }
        Json(json!({ "released": 1 })).into_response()
    }
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .route(AGENT_SESSION_HOLDS_RELEASE, post(release))
        .with_state(f);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// A daemon that joined the fake control at `url`.
fn joined(url: String) -> Daemon {
    Daemon::child_in(&[], &[], |state| {
        let keys = arugula_e2e::DeviceKeys::load_or_create(&state.join("daemon.key")).unwrap();
        let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
        let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
        std::fs::write(state.join("control.json"), saved.to_string()).unwrap();
    })
}

/// An agent block the session `name` is in, or none.
fn open(d: &Daemon, name: Option<&str>) -> u64 {
    let mut config = json!({ "agent": "acp", "command": [crate::agentd::PYTHON, crate::agentd::fake()], "cwd": d.sessions, "prompt": "hello" });
    if let Some(n) = name {
        config["session"] = json!(n);
    }
    let id = d.open_with(json!({ "type": "agent", "config": config }));
    // Its name is read from its events: closing before its first turn ends
    // can beat that read, as it did on Windows (Arugula #1778).
    d.wait(id, "idle");
    id
}

async fn told_once(f: &FakeControl) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(30);
    while f.told.lock().unwrap().is_empty() {
        assert!(Instant::now() < deadline, "control was never told");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Room for a second, wrong one to arrive.
    tokio::time::sleep(Duration::from_secs(2)).await;
    f.told.lock().unwrap().clone()
}

/// A named session's pane closes: control is told its name, once, and
/// nothing else.
#[tokio::test(flavor = "multi_thread")]
async fn a_named_sessions_close_releases_its_holds() {
    let fake = FakeControl::default();
    let d = joined(fake_control(fake.clone()).await);
    let id = open(&d, Some("Rail and Machines"));
    d.post(&format!("/api/panes/{id}/close"), json!({}));
    assert_eq!(told_once(&fake).await, [json!({ "session": "Rail and Machines" })]);
}

/// A session with no name has nothing to release: control isn't asked.
#[tokio::test(flavor = "multi_thread")]
async fn an_unnamed_sessions_close_releases_nothing() {
    let fake = FakeControl::default();
    let d = joined(fake_control(fake.clone()).await);
    let plain = open(&d, None);
    let named = open(&d, Some("ux"));
    d.post(&format!("/api/panes/{plain}/close"), json!({}));
    d.post(&format!("/api/panes/{named}/close"), json!({}));
    // Only the named one's close is told.
    assert_eq!(told_once(&fake).await, [json!({ "session": "ux" })]);
}

/// A control from before the route answers 404: the close still happens,
/// and the daemon goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_control_without_the_route_doesnt_fail_the_close() {
    let fake = FakeControl::default();
    fake.old.store(true, std::sync::atomic::Ordering::SeqCst);
    let d = joined(fake_control(fake.clone()).await);
    let id = open(&d, Some("ux"));
    let closed = d.post(&format!("/api/panes/{id}/close"), json!({}));
    assert!(closed.get("error").is_none(), "{closed}");
    assert_eq!(told_once(&fake).await.len(), 1, "it was asked");
    // The daemon still serves, and a next session closes too.
    let next = open(&d, Some("ui"));
    d.post(&format!("/api/panes/{next}/close"), json!({}));
}
