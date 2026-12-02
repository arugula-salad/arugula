//! Arugula #1491: `watch create` takes a room as `post_thread` and
//! `read_thread` do: a board's id (`brd_…`), an issue's (`iss_…`) or
//! `staff` is sent to control as its thread's own room, on a room target
//! and on a `chat.reply` event's match alike. One control can't find says
//! so, naming it. Against a fake control and a real daemon whose agent
//! block is the fake ACP agent.
#![cfg(unix)]

use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    extract::{Request, State, ws::WebSocketUpgrade},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};

use super::agentd::{Daemon, Mcp, PYTHON, fake};
use super::mention_agent_block::enroll;

#[derive(Clone, Default)]
struct Fake {
    /// The body of each watch asked for, as it came.
    watches: Arc<Mutex<Vec<Value>>>,
}

/// A thread's room, as control's agent route names it for what the agent
/// gave.
fn room_of(named: &str) -> Option<&'static str> {
    match named {
        "brd_1" => Some("ob_board"),
        "iss_1" => Some("ob_issue"),
        "ch_staff" => Some("ch_staff"),
        _ => None,
    }
}

async fn any(State(f): State<Fake>, req: Request) -> Response {
    let (method, at) = (req.method().to_string(), req.uri().to_string());
    let bytes = axum::body::to_bytes(req.into_body(), 1 << 20).await.unwrap();
    let b: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    let path = at.split_once('?').map_or(at.as_str(), |(p, _)| p);
    let messages = path.strip_prefix("/api/daemon/chat/rooms/").and_then(|p| p.strip_suffix("/messages"));
    match (method.as_str(), path, messages.map(room_of)) {
        ("GET", _, Some(Some(room))) => Json(json!({ "room": { "id": room }, "messages": [] })).into_response(),
        ("POST", "/api/daemon/chat/projects/prj_1/staff", _) => Json(json!({ "id": "ch_staff" })).into_response(),
        ("POST", "/api/daemon/watches", _) => {
            let mut w = f.watches.lock().unwrap();
            w.push(b);
            Json(json!({ "id": format!("wch_{}", w.len()), "state": "live", "expires_ms": 1 })).into_response()
        }
        _ => (StatusCode::NOT_FOUND, Json(json!({ "error": "no such room" }))).into_response(),
    }
}

fn serve(f: Fake) -> (tokio::runtime::Runtime, String) {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let url = rt.block_on(async {
        let home = json!({ "project": "prj_1", "name": "Launch crew", "home": "native" });
        let app = Router::new()
            .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
            .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
            .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
            .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
            .route("/api/daemon/access", post(|| async { Json(json!({})) }))
            .route(arugula_control_wire::issues::AGENT_ISSUE_HOME, get(move || async move { Json(home) }))
            .route("/api/relay/dial", get(|up: WebSocketUpgrade| async { up.on_upgrade(|_| async {}) }))
            .fallback(any)
            .with_state(f);
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        at
    });
    (rt, url)
}

#[test]
fn a_watch_on_a_boards_or_an_issues_id_watches_its_threads_room() {
    let f = Fake::default();
    let (_rt, url) = serve(f.clone());
    let d = Daemon::child_in(&[], &[], |state| enroll(state, &url));
    let config = json!({ "agent": "acp", "command": [PYTHON, fake()], "title": "Lead", "prompt": "hello" });
    let block = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(block, "idle");
    let mcp = Mcp::bridge(&d, Some(block));
    let last = |f: &Fake| f.watches.lock().unwrap().last().cloned().unwrap();

    // A room target: the board's channel, the issue's thread, the staff room.
    for (room, want) in [("brd_1", "ob_board"), ("iss_1", "ob_issue"), ("staff", "ch_staff"), ("ob_x", "ob_x")] {
        mcp.call("watch", json!({ "kind": "create", "room": room })).unwrap();
        let w = last(&f);
        assert_eq!(w["targets"], json!([{ "kind": "thread", "room": want }]), "{room}: {w}");
    }

    // A chat.reply event's match, as the chief of staff's recipe makes it.
    let on = json!({ "kind": "create", "event": "chat.reply", "match": { "room": "brd_1", "thread": 4 },
                     "standing": true, "every": "1m" });
    mcp.call("watch", on).unwrap();
    let w = last(&f);
    assert_eq!((&w["match"]["room"], &w["match"]["thread"]), (&json!("ob_board"), &json!(4)), "{w}");

    // A board control doesn't find is named, and no watch is asked for.
    let asked = f.watches.lock().unwrap().len();
    let e = mcp.call("watch", json!({ "kind": "create", "room": "brd_gone" })).unwrap_err();
    assert!(e.contains("room brd_gone") && e.contains("no such room"), "{e}");
    assert_eq!(f.watches.lock().unwrap().len(), asked);
}
