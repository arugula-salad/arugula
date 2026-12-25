//! Arugula #2412: an agent's tool call that reaches control answers within
//! its limit all told, not that limit for each of its requests to control.
//! `read_thread` on `staff` asks three things in a row (the project, the
//! staff room, its messages), and `doc new` asks for its project; against a
//! control that answers slowly, or never, each ends at the limit with
//! #1850's words. A team Doc's `open` and `fill` do too (Arugula #2415),
//! and a library Doc's `fill` is never cut. Against a fake control and a real daemon whose agent block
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

/// A team Doc, `pdc_1` in `prj_1`, as control answers it.
fn team_doc() -> Value {
    use arugula_control_wire::project_docs::{Doc, DocView, Section};
    let doc = Doc {
        id: "pdc_1".into(),
        project: "prj_1".into(),
        title: "Stand-up".into(),
        author: "a".into(),
        agent: None,
        sections: 1,
        written: 0,
        rev: 1,
        created_at: 10,
        updated_at: 20,
        layout: None,
        moved_from: None,
    };
    let section =
        Section { id: "s1".into(), heading: "Notes".into(), intent: "what came up".into(), body: None, rev: 0 };
    let view = DocView {
        doc,
        sections: vec![section],
        assets: vec![],
        writer: true,
        deleter: false,
        link: Some("https://app.test/p/prj_1/docs/pdc_1".into()),
        public: None,
    };
    serde_json::to_value(view).unwrap()
}

/// Control for a team Doc: the team project at once, and the Doc and its
/// comments when `reads` (else never); a write never.
fn team_docs(reads: bool) -> Router {
    Router::new().fallback(move |req: Request| async move {
        let (method, at) = (req.method().to_string(), req.uri().path().to_owned());
        let doc = arugula_control_wire::project_docs::agent_project_doc("prj_1", "pdc_1");
        let comments = arugula_control_wire::chat::agent_messages("pdc_1");
        match (method.as_str(), at.as_str()) {
            ("GET", arugula_control_wire::issues::AGENT_ISSUE_HOME) => {
                Json(json!({ "project": "prj_1", "name": "Launch crew", "home": "native", "team": true }))
                    .into_response()
            }
            ("GET", p) if reads && p == doc => Json(team_doc()).into_response(),
            ("GET", p) if reads && p == comments => Json(json!({ "messages": [] })).into_response(),
            _ => never().await,
        }
    })
}

/// Arugula #2415: a team Doc's `open` reads it through control; with the
/// Doc never coming, it ends at the limit as a read.
#[test]
fn a_team_docs_open_ends_within_the_limit() {
    let (_rt, url) = serve(team_docs(false));
    let (_d, mcp, _) = agent(&url);
    let open = || mcp.call("doc", json!({ "kind": "open", "doc": "pdc_1", "project": "prj_1" }));
    ends_in_time("doc open", open, "can't reach Arugula cloud: no answer in 3s; try again");
}

/// Arugula #2415: a team Doc's `fill` is one PUT through control; with it
/// never answered, it ends at the limit and says it may have gone through.
#[test]
fn a_team_docs_fill_ends_within_the_limit_and_may_have_gone_through() {
    let (_rt, url) = serve(team_docs(true));
    let (_d, mcp, _) = agent(&url);
    let opened = mcp.call("doc", json!({ "kind": "open", "doc": "pdc_1", "project": "prj_1" })).unwrap();
    let block = opened["block"].as_u64().unwrap_or_else(|| panic!("{opened}"));
    let fill = json!({ "kind": "fill", "block": format!("%{block}"), "section": "s1", "markdown": "Shipped." });
    let fill = || mcp.call("doc", fill);
    ends_in_time("doc fill", fill, "no answer in 3s; it may have gone through: check before trying again");
}

/// Arugula #2415: a library Doc is this machine's: with control never
/// answering, its fill is written as ever and nothing is cut.
#[test]
fn a_library_docs_fill_is_never_cut() {
    let (_rt, url) = serve(Router::new().fallback(never));
    let (_d, mcp, _) = agent(&url);
    let sections = json!([{ "heading": "Notes", "intent": "what came up" }]);
    let made =
        mcp.call("doc", json!({ "kind": "new", "title": "Mine", "sections": sections, "private": true })).unwrap();
    let block = made["block"].as_u64().unwrap_or_else(|| panic!("{made}"));
    let section = made["sections"][0]["id"].as_str().unwrap_or_else(|| panic!("{made}")).to_owned();
    let start = Instant::now();
    let fill = json!({ "kind": "fill", "block": format!("%{block}"), "section": section, "markdown": "Mine." });
    let filled = mcp.call("doc", fill).unwrap();
    assert!(start.elapsed() < LIMIT, "{:?}: {filled}", start.elapsed());
    assert_eq!(filled["bytes"], 5, "{filled}");
}

/// Control for a team Doc that answers everything, each Doc request after
/// `each`: the Doc, its comments, and a fill's PUT, answered with the Doc
/// as filled.
fn slow_team_docs(each: Duration) -> Router {
    Router::new().fallback(move |req: Request| async move {
        let (method, at) = (req.method().to_string(), req.uri().path().to_owned());
        let doc = arugula_control_wire::project_docs::agent_project_doc("prj_1", "pdc_1");
        let comments = arugula_control_wire::chat::agent_messages("pdc_1");
        if (method.as_str(), at.as_str()) == ("GET", arugula_control_wire::issues::AGENT_ISSUE_HOME) {
            let home = json!({ "project": "prj_1", "name": "Launch crew", "home": "native", "team": true });
            return Json(home).into_response();
        }
        tokio::time::sleep(each).await;
        match method.as_str() {
            "GET" if at == doc => Json(team_doc()).into_response(),
            "GET" if at == comments => Json(json!({ "messages": [] })).into_response(),
            "PUT" if at == doc => {
                let mut filled = team_doc();
                filled["sections"][0]["body"] = json!("Shipped.");
                filled["sections"][0]["rev"] = json!(1);
                Json(filled).into_response()
            }
            _ => never().await,
        }
    })
}

/// Arugula #2415: control that answers slowly, but within the limit all
/// told, isn't cut: `doc open`'s three reads in a row (the Doc, the
/// block's own read, its comments) and `fill`'s write each land whole.
#[test]
fn a_team_docs_slow_open_and_fill_land_whole_within_the_limit() {
    let (_rt, url) = serve(slow_team_docs(LIMIT / 5));
    let (_d, mcp, _) = agent(&url);
    let opened = mcp.call("doc", json!({ "kind": "open", "doc": "pdc_1", "project": "prj_1" })).unwrap();
    assert_eq!(opened["sections"], json!(["s1"]), "{opened}");
    assert!(opened.get("comments_error").is_none() && opened["comments"] == json!([]), "{opened}");
    let block = opened["block"].as_u64().unwrap_or_else(|| panic!("{opened}"));
    let fill = json!({ "kind": "fill", "block": format!("%{block}"), "section": "s1", "markdown": "Shipped." });
    let filled = mcp.call("doc", fill).unwrap();
    assert_eq!(filled["bytes"], 8, "{filled}");
}

/// Arugula #2415: `doc open`'s reads share the call's one deadline, not
/// one each: each answers well within the limit alone, but the third (its
/// comments) is cut at the call's end, and the Doc opens without them.
#[test]
fn a_team_docs_open_reads_share_one_deadline() {
    let each = LIMIT * 2 / 5;
    let (_rt, url) = serve(slow_team_docs(each));
    let (_d, mcp, _) = agent(&url);
    let start = Instant::now();
    let opened = mcp.call("doc", json!({ "kind": "open", "doc": "pdc_1", "project": "prj_1" })).unwrap();
    let took = start.elapsed();
    assert!(took >= LIMIT && took < LIMIT + Duration::from_secs(2), "{took:?}: {opened}");
    assert_eq!(opened["sections"], json!(["s1"]), "{opened}");
    let e = opened["comments_error"].as_str().unwrap_or_else(|| panic!("{opened}"));
    assert!(e.contains("can't reach Arugula cloud: no answer in 3s; try again"), "{e}");
}

/// Arugula #2415: a team Doc's `fill` on a block that hasn't read its Doc
/// reads it and then writes (#1764): with each taking a third of the
/// limit, the read and the write share the call's one deadline and the
/// fill lands whole. The block is left unread by a maintenance answer to
/// its own reads, after the read that made it; then control turns slow.
#[test]
fn a_team_docs_slow_read_then_write_fill_lands_whole() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };
    let (slow, reads, slow_reads) =
        (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (s, r, sr) = (slow.clone(), reads.clone(), slow_reads.clone());
    let control = Router::new().fallback(move |req: Request| {
        let (s, r, sr) = (s.clone(), r.clone(), sr.clone());
        async move {
            let (method, at) = (req.method().to_string(), req.uri().path().to_owned());
            let doc = arugula_control_wire::project_docs::agent_project_doc("prj_1", "pdc_1");
            let comments = arugula_control_wire::chat::agent_messages("pdc_1");
            let slow = s.load(Ordering::SeqCst);
            match (method.as_str(), at.as_str()) {
                ("GET", arugula_control_wire::issues::AGENT_ISSUE_HOME) => {
                    Json(json!({ "project": "prj_1", "name": "Launch crew", "home": "native", "team": true }))
                        .into_response()
                }
                ("GET", p) if p == doc && slow => {
                    sr.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(LIMIT / 3).await;
                    Json(team_doc()).into_response()
                }
                ("GET", p) if p == doc && r.fetch_add(1, Ordering::SeqCst) == 0 => Json(team_doc()).into_response(),
                ("GET", p) if p == doc => {
                    let down = json!({ "reason": arugula_control_wire::maintenance::MAINTENANCE });
                    (axum::http::StatusCode::SERVICE_UNAVAILABLE, Json(down)).into_response()
                }
                ("GET", p) if p == comments => Json(json!({ "messages": [] })).into_response(),
                ("PUT", p) if p == doc && slow => {
                    tokio::time::sleep(LIMIT / 3).await;
                    let mut filled = team_doc();
                    filled["sections"][0]["body"] = json!("Shipped.");
                    filled["sections"][0]["rev"] = json!(1);
                    Json(filled).into_response()
                }
                _ => never().await,
            }
        }
    });
    let (_rt, url) = serve(control);
    let (_d, mcp, _) = agent(&url);
    // The block is made, then can't read its Doc: open says so, and the
    // block stays, this agent's, unread.
    let open = mcp.call("doc", json!({ "kind": "open", "doc": "pdc_1", "project": "prj_1" }));
    assert!(open.as_ref().is_err_and(|e| e.starts_with("Offline: read-only")), "{open:?}");
    let listed = mcp.call("doc", json!({ "kind": "list" })).unwrap();
    let block = listed["team_docs"][0]["open"].as_u64().unwrap_or_else(|| panic!("{listed}"));

    slow.store(true, Ordering::SeqCst);
    let start = Instant::now();
    let fill = json!({ "kind": "fill", "block": format!("%{block}"), "section": "s1", "markdown": "Shipped." });
    let filled = mcp.call("doc", fill).unwrap();
    let took = start.elapsed();
    assert_eq!(filled["bytes"], 8, "{filled}");
    assert_eq!(slow_reads.load(Ordering::SeqCst), 1, "the fill read the Doc first");
    assert!(took >= LIMIT * 2 / 3 && took < LIMIT, "{took:?}: a read and a write, each a third of the limit");
}
