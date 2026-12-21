//! Arugula #2412: an agent's tool call that reaches control answers within
//! its limit all told, not that limit for each of its requests to control.
//! `read_thread` on `staff` asks three things in a row (the project, the
//! staff room, its messages), and `doc new` asks for its project; against a
//! control that answers slowly, or never, each ends at the limit with
//! #1850's words. Against a fake control and a real daemon whose agent block
//! is the fake ACP agent, with the limit cut to seconds
//! (`ARUGULA_AGENT_LIMIT_MS`).
#![cfg(unix)]

use std::time::{Duration, Instant};

use axum::{
    Json, Router,
    extract::{Request, ws::WebSocketUpgrade},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};

use super::agentd::{Daemon, Mcp, PYTHON, fake};
use super::mention_agent_block::enroll;

/// The limit the daemon runs with here.
const LIMIT: Duration = Duration::from_millis(3000);

/// What an agent's route answers: the project and the staff room slowly,
/// each well within the limit; anything else never.
async fn slow_or_never(req: Request) -> Response {
    let (method, at) = (req.method().to_string(), req.uri().path().to_owned());
    let slow = LIMIT / 3;
    match (method.as_str(), at.as_str()) {
        ("GET", arugula_control_wire::issues::AGENT_ISSUE_HOME) => {
            tokio::time::sleep(slow).await;
            Json(json!({ "project": "prj_1", "name": "Launch crew", "home": "native" })).into_response()
        }
        ("POST", "/api/daemon/chat/projects/prj_1/staff") => {
            tokio::time::sleep(slow).await;
            Json(json!({ "id": "ch_staff" })).into_response()
        }
        _ => {
            tokio::time::sleep(Duration::from_secs(600)).await;
            Json(json!({})).into_response()
        }
    }
}

/// Never answers what an agent asks.
async fn never() -> Response {
    tokio::time::sleep(Duration::from_secs(600)).await;
    Json(Value::Null).into_response()
}

fn serve(agents: Router) -> (tokio::runtime::Runtime, String) {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let url = rt.block_on(async {
        let app = Router::new()
            .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
            .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
            .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
            .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
            .route("/api/daemon/access", post(|| async { Json(json!({})) }))
            .route("/api/relay/dial", get(|up: WebSocketUpgrade| async { up.on_upgrade(|_| async {}) }))
            .merge(agents);
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        at
    });
    (rt, url)
}

/// A daemon joined to the control at `url`, an MCP session as its agent
/// block, and the block.
fn agent(url: &str) -> (Daemon, Mcp, u64) {
    let ms = LIMIT.as_millis().to_string();
    let d = Daemon::child_in(&[], &[("ARUGULA_AGENT_LIMIT_MS", &ms)], |state| enroll(state, url));
    let config = json!({ "agent": "acp", "command": [PYTHON, fake()], "title": "Chief of staff", "prompt": "hello" });
    let block = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(block, "idle");
    let mcp = Mcp::bridge(&d, Some(block));
    (d, mcp, block)
}

/// `call` fails within the limit and a little, with #1850's words.
fn ends_in_time(what: &str, call: impl FnOnce() -> Result<Value, String>, said: &str) {
    let start = Instant::now();
    let e = call().expect_err(what);
    let took = start.elapsed();
    assert!(took < LIMIT + Duration::from_secs(2), "{what} took {took:?}: {e}");
    assert!(e.contains(said), "{what}: {e}");
}

#[test]
fn read_thread_on_staff_ends_within_the_limit_all_told() {
    let (_rt, url) = serve(Router::new().fallback(slow_or_never));
    let (_d, mcp, _) = agent(&url);
    // The project and the staff room come, each in a third of the limit;
    // the messages never do. Before #2412 that was 30 seconds for each.
    let read = || mcp.call("read_thread", json!({ "room": "staff" }));
    ends_in_time("read_thread", read, "can't reach Arugula cloud: no answer in 3s; try again");
}

#[test]
fn doc_new_ends_within_the_limit_when_control_never_answers() {
    let (_rt, url) = serve(Router::new().fallback(never));
    let (_d, mcp, _) = agent(&url);
    let new = || mcp.call("doc", json!({ "kind": "new", "title": "Stand-up", "project": "prj_1" }));
    ends_in_time("doc new", new, "no answer in 3s; try again");
    // read_thread too, on the first thing it asks.
    let read = || mcp.call("read_thread", json!({ "room": "staff" }));
    ends_in_time("read_thread", read, "can't reach Arugula cloud: no answer in 3s; try again");
}

#[test]
fn a_wait_longer_than_the_limit_is_never_cut() {
    let (_rt, url) = serve(Router::new().fallback(never));
    let (_d, mcp, block) = agent(&url);
    // It waits on purpose, past the limit, and says it's still running.
    let asked = Duration::from_secs(5);
    let start = Instant::now();
    // The idle block never asks for input here.
    let wait = json!({ "pane": format!("%{block}"), "until": "needs_input", "timeout": 5 });
    let waited = mcp.call("wait", wait).unwrap();
    let took = start.elapsed();
    assert!(took >= asked, "{took:?}: {waited}");
    assert_eq!(waited["state"], "still running", "{waited}");
}
