//! Arugula #1417: the chief of staff on a machine asks its person to approve
//! a start or a close on a card (`ask_approval`), the person's Approve
//! reaches this machine as `agents.approved`, which starts an agent block on
//! the issue (or closes blocks) here, and the card's `ask.answered` wakes the
//! chief of staff through its watch, or its answer does with no watch
//! (Arugula #1465). Against a fake control (it takes the
//! card, plays the person's Approve on the relay socket, and fires the
//! watch) and a real daemon whose agents are the fake ACP agent.
#![cfg(unix)]

use std::{
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    extract::{
        Request, State,
        ws::{Message, WebSocketUpgrade},
    },
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};

use super::agentd::{Daemon, Mcp, PYTHON, entries, fake};
use super::mention_agent_block::enroll;

#[derive(Clone, Default)]
struct Fake {
    /// Every call but the relay's: method and path, and its body.
    calls: Arc<Mutex<Vec<(String, Value)>>>,
    /// What the daemon said on its relay socket, and what's for it to hear.
    said: Arc<Mutex<Vec<Value>>>,
    outbox: Arc<Mutex<Vec<String>>>,
    /// The project's linked repos (`owner/name`), as control lists them.
    repos: Arc<Mutex<Vec<String>>>,
}

impl Fake {
    fn asked(&self, what: &str) -> Vec<Value> {
        self.calls.lock().unwrap().iter().filter(|(c, _)| c.starts_with(what)).map(|(_, b)| b.clone()).collect()
    }

    /// The daemon's answer to op `id`, once it gives one.
    fn answer(&self, id: &str) -> Option<Value> {
        self.said.lock().unwrap().iter().find(|v| v["t"] == "op.done" && v["id"] == id).map(|v| v["answer"].clone())
    }

    fn send(&self, op: Value) {
        self.outbox.lock().unwrap().push(op.to_string());
    }
}

async fn any(State(f): State<Fake>, req: Request) -> Response {
    let (method, at) = (req.method().to_string(), req.uri().to_string());
    let bytes = axum::body::to_bytes(req.into_body(), 1 << 20).await.unwrap();
    let b: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    f.calls.lock().unwrap().push((format!("{method} {at}"), b.clone()));
    let path = at.split_once('?').map_or(at.as_str(), |(p, _)| p);
    let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match (method.as_str(), segs.as_slice()) {
        ("POST", ["api", "daemon", "projects", "prj_1", "proposals"]) => {
            let n = f.asked("POST /api/daemon/projects/prj_1/proposals").len() - 1;
            // An older control refuses a field it doesn't know.
            if b["supersedes"] == "prp_refused" {
                let e = json!({ "error": "unknown field `supersedes`, expected one of `proposal`" });
                return (StatusCode::UNPROCESSABLE_ENTITY, Json(e)).into_response();
            }
            let withdrew = b["supersedes"].as_str().map(|s| json!([s])).unwrap_or(json!([]));
            Json(json!({ "ask": format!("prp_{n}"), "room": "dm_staff", "seq": 40 + n,
                "link": format!("https://app.example/p/prj_1/chat/dm_staff?msg={}", 40 + n), "withdrew": withdrew }))
            .into_response()
        }
        ("POST", ["api", "daemon", "projects", "prj_1", "proposals", "prp_done", "cancel"]) => {
            (StatusCode::CONFLICT, Json(json!({ "error": "it's approved already" }))).into_response()
        }
        ("POST", ["api", "daemon", "projects", "prj_1", "proposals", ask, "cancel"]) => {
            Json(json!({ "ask": ask })).into_response()
        }
        ("POST", ["api", "daemon", "watches"]) => {
            let n = f.asked("POST /api/daemon/watches").len() - 1;
            Json(json!({ "id": format!("wch_{n}"), "state": "live", "expires_ms": 1 })).into_response()
        }
        ("GET", ["api", "projects", "prj_1", "repos"]) => {
            let repos: Vec<Value> = f.repos.lock().unwrap().iter().map(|r| json!({ "full_name": r })).collect();
            Json(json!({ "repos": repos })).into_response()
        }
        ("PUT", ["api", "daemon", "chat", "mention-state"]) => Json(json!({})).into_response(),
        // The chief of staff's log lines (Arugula #1771).
        ("POST", ["api", "daemon", "chat", "projects", "prj_1", "staff"]) => {
            Json(json!({ "id": "dm_staff", "name": "staff" })).into_response()
        }
        ("POST", ["api", "daemon", "chat", "rooms", "dm_staff", "messages"]) => {
            Json(json!({ "seq": 90 })).into_response()
        }
        ("GET", ["api", "daemon", "boards", "brd_1"]) => Json(board_view()).into_response(),
        _ => (StatusCode::NOT_FOUND, Json(json!({ "error": format!("no route {method} {path}") }))).into_response(),
    }
}

async fn dial(State(f): State<Fake>, up: WebSocketUpgrade) -> Response {
    up.on_upgrade(|ws| async move {
        let (mut tx, mut rx) = ws.split();
        let mut tick = tokio::time::interval(std::time::Duration::from_millis(50));
        loop {
            tokio::select! {
                m = rx.next() => {
                    let Some(Ok(Message::Text(t))) = m else { if m.is_none() { break } else { continue } };
                    if let Ok(v) = serde_json::from_str::<Value>(t.as_str()) {
                        f.said.lock().unwrap().push(v);
                    }
                }
                _ = tick.tick() => {
                    let out: Vec<String> = std::mem::take(&mut *f.outbox.lock().unwrap());
                    for o in out {
                        let _ = tx.send(Message::Text(o.into())).await;
                    }
                }
            }
        }
    })
}

/// Board `brd_1` with one row, on #12, as the platform sends it.
fn board_view() -> Value {
    let lane = |id: &str, rows: Value| json!({ "id": format!("lane_{id}"), "rev": 0, "title": id, "kind": "lane", "rows": rows });
    json!({
        "board": { "id": "brd_1", "project": "prj_1", "title": "Launch", "created_by": "a1", "created_at": 1,
                   "updated_at": 1, "progress": { "done": 0, "total": 1, "proven": 0 } },
        "groups": [],
        "zones": [
            lane("next", json!([{ "id": "row_1", "rev": 1, "pointer": { "kind": "issue", "id": "iss_12" },
                "note": "", "status": "none", "lane": "next", "attachments": [],
                "live": { "state": "open", "kind": "native", "number": 12, "title": "" },
                "created_at": 1, "updated_at": 1 }])),
            lane("doing", json!([])),
            lane("review", json!([])),
            lane("done", json!([])),
        ],
    })
}

/// A board ask as a control from before Arugula #1465 reads it: its JSON
/// extractor refuses a field it doesn't know, with axum's own answer.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct OldAsk {
    who: String,
    question: String,
    #[serde(default)]
    why: Option<String>,
    #[serde(default)]
    options: Vec<String>,
    #[serde(default)]
    recommend: Option<String>,
}

async fn old_ask(
    State(f): State<Fake>,
    body: Result<Json<OldAsk>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let ok = body.is_ok();
    f.calls.lock().unwrap().push((format!("POST /api/daemon/boards/brd_1/rows/row_1/ask {ok}"), json!(ok)));
    match body {
        Ok(_) => Json(board_view()).into_response(),
        Err(e) => e.into_response(),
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
            .route("/api/relay/dial", get(dial))
            .route("/api/daemon/boards/brd_1/rows/row_1/ask", post(old_ask))
            .fallback(any)
            .with_state(f);
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        at
    });
    (rt, url)
}

/// Runs `git ARGS` in `dir`, as a test identity.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// What the fake agent in block `id` was prompted with, every turn's.
fn prompts(d: &Daemon, id: u64) -> String {
    let Some(sid) = d.state(id)["session_id"].as_str().map(str::to_owned) else { return String::new() };
    std::fs::read_to_string(d.sessions.join(format!("prompt-{sid}.json"))).unwrap_or_default()
}

fn pane(d: &Daemon, id: u64) -> Option<Value> {
    d.get("/api/panes").as_array().unwrap().iter().find(|p| p["id"] == id).cloned()
}

#[test]
fn the_chief_of_staff_asks_the_person_approves_and_an_agent_starts_on_the_issue() {
    let f = Fake::default();
    let (_rt, url) = serve(f.clone());
    // A clone whose origin is a bare repo: the chief of staff works in it.
    let tmp = std::env::temp_dir().join(format!("arugula-cards-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let tmp = tmp.canonicalize().unwrap();
    git(&tmp, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
    git(&tmp, &["init", "-q", "-b", "main", "work"]);
    let work = tmp.join("work");
    git(&work, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&work, &["remote", "add", "origin", tmp.join("origin.git").to_str().unwrap()]);
    git(&work, &["push", "-q", "origin", "main"]);
    // Claude Code, as an approved start runs it, is the fake agent.
    let agents = tmp.join("agents");
    let bin = agents.join("claude/node_modules/.bin");
    std::fs::create_dir_all(&bin).unwrap();
    let acp = bin.join("claude-agent-acp");
    std::fs::write(&acp, format!("#!/bin/sh\nexec {PYTHON} {} \"$@\"\n", fake())).unwrap();
    std::fs::set_permissions(&acp, std::fs::Permissions::from_mode(0o755)).unwrap();

    let agents_dir = agents.display().to_string();
    let d = Daemon::child_in(&[], &[("ARUGULA_AGENTS_DIR", &agents_dir)], |state| enroll(state, &url));
    d.wait_for("the daemon on the relay", || f.said.lock().unwrap().iter().any(|v| v["t"] == "ops"));
    let ops = f.said.lock().unwrap().iter().find(|v| v["t"] == "ops").cloned().unwrap();
    assert!(ops["ops"].as_array().unwrap().contains(&json!("agents.approved")), "{ops}");

    // The chief of staff: an agent block in the clone.
    let config = json!({ "agent": "acp", "command": [PYTHON, fake()], "cwd": work, "title": "Chief of staff",
        "prompt": "hello" });
    let chief = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(chief, "idle");
    let mcp = Mcp::bridge(&d, Some(chief));

    // It asks: a card, which it watches. It does nothing itself.
    let before = d.get("/api/panes").as_array().unwrap().len();
    let asked = mcp
        .call("ask_approval", json!({ "action": "start", "issue": "#12", "why": "it's next", "project": "prj_1" }))
        .unwrap();
    assert_eq!(asked["ask"], "prp_0", "{asked}");
    assert!(asked["summary"].as_str().unwrap().contains("no watch needed"), "{asked}");
    let card = &f.asked("POST /api/daemon/projects/prj_1/proposals")[0];
    assert_eq!(
        card["proposal"],
        json!({ "action": "start", "number": 12, "prompt": null, "repo": null,
        "why": "it's next" })
    );
    assert_eq!((&card["session"], &card["pane"]), (&json!("Chief of staff"), &json!(chief)), "{card}");
    assert_eq!(d.get("/api/panes").as_array().unwrap().len(), before, "nothing started");
    let watched =
        mcp.call("watch", json!({ "kind": "create", "event": "ask.answered", "match": { "ask": "prp_0" } })).unwrap();
    assert_eq!(watched["id"], "wch_0", "{watched}");
    let watch = f.asked("POST /api/daemon/watches")[0].clone();
    assert_eq!((&watch["event"], &watch["match"]["ask"]), (&json!("ask.answered"), &json!("prp_0")), "{watch}");
    // Refused here, before control: what isn't the card's.
    let why = mcp.call("ask_approval", json!({ "action": "close", "blocks": [chief], "why": "x" })).unwrap_err();
    assert!(why.contains("your own block"), "{why}");
    let why = mcp.call("ask_approval", json!({ "action": "start", "issue": "#12", "why": "" })).unwrap_err();
    assert!(why.contains("say why"), "{why}");

    // The person approves on the card: control asks this machine.
    f.send(json!({ "t": "op", "id": "approve-1", "op": { "op": "agents.approved", "ask": "prp_0",
        "project": "prj_1", "action": "start", "session": "Chief of staff", "pane": chief,
        "issue": { "id": "iss_12", "number": 12, "title": "Fix the login" } } }));
    d.wait_for("its answer", || f.answer("approve-1").is_some());
    let a = f.answer("approve-1").unwrap();
    assert_eq!(a["answer"], "approved", "{a}");
    let block = a["block"].as_u64().unwrap();
    assert!(a["said"].as_str().unwrap().starts_with(&format!("started agent block %{block} on #12")), "{a}");

    // An agent block on the issue, in a worktree of the clone on its branch.
    let p = pane(&d, block).expect("the new block");
    assert_eq!(p["session_name"], "issue-12", "a tab of its own: {p}");
    // Arugula #1518: in the card's project, though its clone is in none.
    assert_eq!(p["session_project"]["id"], "prj_1", "the card's project: {p}");
    let b = d.get(&format!("/api/blocks/{block}"));
    let config = &b["state"];
    assert_eq!((&config["agent"], &config["title"]), (&json!("claude"), &json!("#12 Fix the login")), "{b}");
    assert_eq!(config["work"], json!({ "issue": "#12", "project": "prj_1" }), "{b}");
    assert_eq!(config["user_settings"], true, "{b}");
    // Arugula #1543: mode auto with the lead's tools, no card per command.
    let allow: Vec<Value> = arugulad_base::approvals::LEAD_ALLOW.iter().map(|t| json!({ "tool": t })).collect();
    assert_eq!((&config["permission_mode"], &config["allow"]), (&json!("auto"), &json!(allow)), "{b}");
    let cwd = config["cwd"].as_str().unwrap();
    assert_eq!(config["worktree"], cwd, "{b}");
    assert!(Path::new(cwd).is_dir() && cwd != work.to_str().unwrap(), "{cwd}");
    assert_eq!(git(Path::new(cwd), &["branch", "--show-current"]), "feat/12-fix-the-login");
    d.wait(block, "idle");
    assert!(prompts(&d, block).contains("Work on #12, \\\"Fix the login\\\"."), "{}", prompts(&d, block));
    // Arugula #1440: told first that it leads #12's thread.
    assert!(prompts(&d, block).contains("You lead that issue's thread"), "{}", prompts(&d, block));

    // The card's answer reaches the chief of staff: its watch fires.
    let session = watch["session"].as_str().unwrap();
    f.send(json!({ "t": "op", "id": "m-wch_0", "op": { "op": "agents.mention", "room": "wch_0", "seq": 0,
        "author": "Arugula", "text": format!("ask.answered: prp_0 approved, started %{block}"),
        "watch": { "id": "wch_0", "session": session } } }));
    d.wait_for("the chief of staff woken", || prompts(&d, chief).contains("ask.answered: prp_0 approved"));

    // A close: asked, approved, and the block goes.
    let asked = mcp
        .call(
            "ask_approval",
            json!({ "action": "close", "blocks": [format!("%{block}")],
        "why": "#12 is done", "project": "prj_1" }),
        )
        .unwrap();
    assert_eq!(asked["ask"], "prp_1", "{asked}");
    let card = &f.asked("POST /api/daemon/projects/prj_1/proposals")[1];
    assert_eq!(card["proposal"]["blocks"], json!([block]), "{card}");
    assert_eq!(card["blocks"][0]["id"], format!("%{block}"), "{card}");
    assert_eq!(card["blocks"][0]["title"], "#12 Fix the login", "{card}");
    assert!(pane(&d, block).is_some(), "not closed by asking");
    f.send(json!({ "t": "op", "id": "approve-2", "op": { "op": "agents.approved", "ask": "prp_1",
        "project": "prj_1", "action": "close", "session": "Chief of staff", "pane": chief, "blocks": [block] } }));
    d.wait_for("its answer", || f.answer("approve-2").is_some());
    let a = f.answer("approve-2").unwrap();
    assert_eq!(a["answer"], "approved", "{a}");
    assert!(a["said"].as_str().unwrap().starts_with(&format!("closed %{block}")), "{a}");
    assert!(pane(&d, block).is_none(), "closed");

    // Arugula #1853: a terminal pane (an old `claude` setup, say) goes on
    // a card by what runs in it, and closes too.
    let shell = d.post("/api/run", json!({ "command": "sleep 300" }))["pane"].as_u64().unwrap();
    let asked = mcp
        .call("ask_approval", json!({ "action": "close", "blocks": [shell], "why": "retired", "project": "prj_1" }))
        .unwrap();
    assert_eq!(asked["ask"], "prp_2", "{asked}");
    let card = &f.asked("POST /api/daemon/projects/prj_1/proposals")[2];
    assert_eq!(card["blocks"][0]["id"], format!("%{shell}"), "{card}");
    assert!(card["blocks"][0]["title"].as_str().unwrap().starts_with("shell: "), "{card}");
    f.send(json!({ "t": "op", "id": "approve-3", "op": { "op": "agents.approved", "ask": "prp_2",
        "project": "prj_1", "action": "close", "session": "Chief of staff", "pane": chief, "blocks": [shell] } }));
    d.wait_for("its answer", || f.answer("approve-3").is_some());
    let a = f.answer("approve-3").unwrap();
    assert_eq!(a["answer"], "approved", "{a}");
    assert!(a["said"].as_str().unwrap().starts_with(&format!("closed %{shell}")), "{a}");
    assert!(pane(&d, shell).is_none(), "closed");

    // Arugula #1518: a card in another project than the owner's default
    // (prj_1, here) puts its tab in its own.
    f.send(json!({ "t": "op", "id": "approve-5", "op": { "op": "agents.approved", "ask": "prp_4",
        "project": "prj_2", "action": "start", "session": "Chief of staff", "pane": chief,
        "issue": { "id": "iss_14", "number": 14, "title": "Elsewhere" } } }));
    d.wait_for("its answer", || f.answer("approve-5").is_some());
    let a = f.answer("approve-5").unwrap();
    assert_eq!(a["answer"], "approved", "{a}");
    let p = pane(&d, a["block"].as_u64().unwrap()).expect("the new block");
    assert_eq!(p["session_project"]["id"], "prj_2", "the card's project, not the default: {p}");

    // A same-name tab already in a project, whichever, is no reason to leave
    // the start in it: issue-15's tab is in the owner's default (prj_1) and
    // moves to the card's (prj_2); issue-16's is in the card's (prj_1) and
    // stays.
    for (n, number, ask_id, project) in [(6, 15, "prp_5", "prj_2"), (7, 16, "prp_6", "prj_1")] {
        let name = format!("issue-{number}");
        let shell = d.post("/api/run", json!({ "session": name }))["pane"].as_u64().unwrap();
        d.wait_for("its tab in the default project", || {
            pane(&d, shell).is_some_and(|p| p["session_project"]["id"] == "prj_1")
        });
        let tab = pane(&d, shell).unwrap()["session"].clone();
        let ask = format!("approve-{n}");
        f.send(json!({ "t": "op", "id": ask, "op": { "op": "agents.approved", "ask": ask_id,
            "project": project, "action": "start", "session": "Chief of staff", "pane": chief,
            "issue": { "id": format!("iss_{number}"), "number": number, "title": "Same name" } } }));
        d.wait_for("its answer", || f.answer(&ask).is_some());
        let a = f.answer(&ask).unwrap();
        assert_eq!(a["answer"], "approved", "{a}");
        let p = pane(&d, a["block"].as_u64().unwrap()).expect("the new block");
        assert_eq!((&p["session_name"], &p["session"]), (&json!(name), &tab), "the same tab: {p}");
        assert_eq!(p["session_project"]["id"], project, "the card's project: {p}");
    }

    // The chief of staff is gone (moved, Arugula #1340): its card's start
    // fails, and nothing opens in some other directory.
    drop(mcp);
    d.post(&format!("/api/panes/{chief}/close"), json!({}));
    d.wait_for("closed", || pane(&d, chief).is_none());
    let before = d.get("/api/panes").as_array().unwrap().len();
    f.send(json!({ "t": "op", "id": "approve-4", "op": { "op": "agents.approved", "ask": "prp_3",
        "project": "prj_1", "action": "start", "session": "Chief of staff", "pane": chief,
        "issue": { "id": "iss_13", "number": 13, "title": "Another" } } }));
    d.wait_for("its answer", || f.answer("approve-4").is_some());
    let a = f.answer("approve-4").unwrap();
    assert_eq!(a["answer"], "failed", "{a}");
    assert!(a["error"].as_str().unwrap().contains("isn't running on"), "{a}");
    assert_eq!(d.get("/api/panes").as_array().unwrap().len(), before, "nothing started");

    drop(d);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Arugula #1465: a Claude Code chief of staff's card names its
/// conversation, and the answer control tells it, tagged with the card's
/// `prp_…`, wakes it with no watch: the person's answer and note, framed as
/// theirs, once.
#[test]
fn a_cards_answer_wakes_the_conversation_that_asked_with_no_watch() {
    let f = Fake::default();
    let (_rt, url) = serve(f.clone());
    let tmp = std::env::temp_dir().join(format!("arugula-answer-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let bin = tmp.join("agents/claude/node_modules/.bin");
    std::fs::create_dir_all(&bin).unwrap();
    // The asker works in a repo: a start from one that doesn't has its own rules (Arugula #1787).
    git(&tmp, &["init", "-q", "-b", "main"]);
    let acp = bin.join("claude-agent-acp");
    std::fs::write(&acp, format!("#!/bin/sh\nexec {PYTHON} {} \"$@\"\n", fake())).unwrap();
    std::fs::set_permissions(&acp, std::fs::Permissions::from_mode(0o755)).unwrap();
    let agents_dir = tmp.join("agents").display().to_string();
    let d = Daemon::child_in(&[], &[("ARUGULA_AGENTS_DIR", &agents_dir)], |state| enroll(state, &url));
    d.wait_for("the daemon on the relay", || f.said.lock().unwrap().iter().any(|v| v["t"] == "ops"));

    let config = json!({ "agent": "claude", "cwd": tmp, "title": "Chief of staff", "prompt": "hello" });
    let chief = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(chief, "idle");
    let session = d.state(chief)["session_id"].as_str().expect("its session").to_owned();
    let mcp = Mcp::bridge(&d, Some(chief));
    let asked = mcp
        .call("ask_approval", json!({ "action": "start", "issue": "#12", "why": "it's next", "project": "prj_1" }))
        .unwrap();
    assert_eq!(asked["ask"], "prp_0", "{asked}");
    let card = &f.asked("POST /api/daemon/projects/prj_1/proposals")[0];
    assert_eq!(card["conversation"], json!({ "agent": "claude", "id": session }), "{card}");
    assert!(f.asked("POST /api/daemon/watches").is_empty(), "no watch");

    // The person answers: control tells the conversation that asked.
    let said = "Ada approved your card prp_0 (start an agent on #12 Fix the login): started agent block %9.\nAda's note: \"go\"";
    let op = |id: &str| {
        json!({ "t": "op", "id": id, "op": { "op": "agents.mention", "room": "prp_0", "room_name": "answer",
        "seq": 0, "author": "Arugula", "text": said, "watch": { "id": "prp_0", "session": session } } })
    };
    f.send(op("m-1"));
    d.wait_for("its answer", || f.answer("m-1").is_some());
    assert_eq!(f.answer("m-1").unwrap()["routed"]["step"], "named");
    d.wait_for("the chief of staff woken", || prompts(&d, chief).contains("Your ask prp_0 was answered"));
    let p = prompts(&d, chief);
    assert!(p.contains("started agent block %9") && p.contains("Ada's note"), "{p}");
    // Sent again (control lost the daemon's answer): told once.
    d.wait(chief, "idle");
    f.send(op("m-2"));
    d.wait_for("its answer", || f.answer("m-2").is_some());
    assert_eq!(prompts(&d, chief).matches("Your ask prp_0 was answered").count(), 1, "once");

    // The done-when, on a machine: it adds a to-do with no watch, ends its
    // turn, and Done wakes it with the note; the to-do leaves its list.
    let added = mcp
        .call("todo", json!({ "kind": "add", "what": "Run the migration", "why": "it needs your prod credentials" }))
        .unwrap();
    assert_eq!(added["todo"], "prp_1", "{added}");
    assert!(added["summary"].as_str().unwrap().contains("no watch needed"), "{added}");
    let card = &f.asked("POST /api/daemon/projects/prj_1/proposals")[1];
    assert_eq!(card["conversation"], json!({ "agent": "claude", "id": session }), "{card}");
    assert!(f.asked("POST /api/daemon/watches").is_empty(), "no watch");
    let listed = mcp.call("todo", json!({ "kind": "list" })).unwrap();
    assert!(listed["summary"].as_str().unwrap().contains("prp_1"), "{listed}");
    d.wait(chief, "idle");
    let done = "Your to-do \"Run the migration\" (prp_1) is done: Ada did it.\nAda's note: \"14,203 rows\"";
    f.send(json!({ "t": "op", "id": "m-3", "op": { "op": "agents.mention", "room": "prp_1", "room_name": "answer",
        "seq": 0, "author": "Arugula", "text": done, "watch": { "id": "prp_1", "session": session } } }));
    d.wait_for("woken with the note", || prompts(&d, chief).contains("14,203 rows"));
    let listed = mcp.call("todo", json!({ "kind": "list" })).unwrap();
    assert!(!listed["summary"].as_str().unwrap().contains("prp_1"), "answered, it leaves the list: {listed}");

    // A control from before #1465 refuses a board ask's conversation: the
    // daemon asks again without it, and the ask goes in.
    let asked = mcp
        .call(
            "board_write",
            json!({ "kind": "ask", "board": "brd_1", "item": "#12", "who": "acc", "question": "Ship?" }),
        )
        .unwrap();
    assert!(asked["summary"].as_str().unwrap().contains("Asked on #12."), "{asked}");
    let tries: Vec<Value> = f.asked("POST /api/daemon/boards/brd_1/rows/row_1/ask");
    assert_eq!(tries, [json!(false), json!(true)], "refused with its conversation, taken without");

    drop(mcp);
    drop(d);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn an_agent_supersedes_withdraws_and_reads_its_card_and_says_where_to_answer_it() {
    let f = Fake::default();
    let (_rt, url) = serve(f.clone());
    let tmp = std::env::temp_dir().join(format!("arugula-withdraw-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    git(&tmp, &["init", "-q", "-b", "main"]);
    let d = Daemon::child_in(&[], &[], |state| enroll(state, &url));
    d.wait_for("the daemon on the relay", || f.said.lock().unwrap().iter().any(|v| v["t"] == "ops"));
    let config = json!({ "agent": "acp", "command": [PYTHON, fake()], "cwd": tmp, "title": "Chief of staff",
        "prompt": "hello" });
    let chief = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(chief, "idle");
    let mcp = Mcp::bridge(&d, Some(chief));
    let propose = |extra: Value| {
        let mut a = json!({ "action": "start", "issue": "#12", "why": "it's next", "project": "prj_1" });
        for (k, v) in extra.as_object().unwrap() {
            a[k] = v.clone();
        }
        mcp.call("ask_approval", a)
    };

    // A card says where to answer it.
    let first = propose(json!({})).unwrap();
    let said = first["summary"].as_str().unwrap();
    assert!(said.contains("Approve or Deny it here: https://app.example/p/prj_1/chat/dm_staff?msg=40"), "{said}");
    assert_eq!(first["link"], "https://app.example/p/prj_1/chat/dm_staff?msg=40", "{first}");
    assert!(f.asked("POST /api/daemon/projects/prj_1/proposals")[0].get("supersedes").is_none());

    // The next replaces it: sent as `supersedes`, and the answer names the withdrawn card.
    let second = propose(json!({ "supersedes": "prp_0" })).unwrap();
    assert_eq!((&second["ask"], &second["withdrew"]), (&json!("prp_1"), &json!(["prp_0"])), "{second}");
    let said = second["summary"].as_str().unwrap();
    assert!(said.contains("replaced prp_0, withdrawn") && said.contains("msg=41"), "{said}");
    assert_eq!(f.asked("POST /api/daemon/projects/prj_1/proposals")[1]["supersedes"], "prp_0");
    let bad = propose(json!({ "supersedes": "12" })).unwrap_err();
    assert!(bad.contains("prp_"), "{bad}");

    // A control from before `supersedes` refuses it: sent again without, and told the old one stands.
    let old = propose(json!({ "supersedes": "prp_refused" })).unwrap();
    let said = old["summary"].as_str().unwrap();
    assert!(said.contains("prp_refused still stands"), "{said}");
    let sent = f.asked("POST /api/daemon/projects/prj_1/proposals");
    assert_eq!((sent.len(), sent[2]["supersedes"].as_str(), sent[3].get("supersedes")), (4, Some("prp_refused"), None));

    // Withdrawn, as the agent that asked; a card already answered says why not.
    let w = mcp.call("ask_approval", json!({ "action": "withdraw", "ask": "prp_1", "project": "prj_1" })).unwrap();
    assert_eq!(w["state"], "cancelled", "{w}");
    assert!(w["summary"].as_str().unwrap().contains("Withdrew card prp_1"), "{w}");
    let cancel = &f.asked("POST /api/daemon/projects/prj_1/proposals/prp_1/cancel")[0];
    assert_eq!(cancel, &json!({ "session": "Chief of staff" }));
    let why =
        mcp.call("ask_approval", json!({ "action": "withdraw", "ask": "prp_done", "project": "prj_1" })).unwrap_err();
    assert!(why.contains("prp_done wasn't withdrawn: it's approved already"), "{why}");
    let why = mcp.call("ask_approval", json!({ "action": "withdraw", "project": "prj_1" })).unwrap_err();
    assert!(why.contains("withdraw needs ask"), "{why}");

    drop(mcp);
    drop(d);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// The reason pane `id` shows, while it needs input.
fn needs(d: &Daemon, id: u64) -> Option<Value> {
    pane(d, id).filter(|p| p["attention"] == "needs_input").map(|p| p["reason"].clone())
}

/// The attention pane `id` shows in each place that says it: `list panes`
/// (`/api/panes`), `attention` (`/api/attention`, or `none` when it isn't
/// listed) and `describe` (its summary, and its agent's own state).
fn attention_everywhere(d: &Daemon, id: u64) -> [String; 4] {
    let s = |v: &Value| v.as_str().unwrap_or("none").to_owned();
    let listed = d.get("/api/attention").as_array().unwrap().iter().find(|i| i["pane"] == id).cloned();
    let described = d.get(&format!("/api/blocks/{id}"));
    [
        s(&pane(d, id).unwrap()["attention"]),
        s(&listed.unwrap_or_default()["state"]),
        s(&described["info"]["attention"]),
        s(&described["state"]["attention"]),
    ]
}

/// Arugula #1464's done-when, with #2170's: an agent block on a machine
/// raises a card, and its pane waits on its person for it (unpushed: the
/// card was) until the person's answer reaches this daemon, which wakes the
/// agent with it. A to-do doesn't make it wait: its agent goes on, and
/// `list panes`, `attention` and `describe` agree it isn't waiting while the
/// to-do is open, its answer still waking the agent.
#[test]
fn an_agent_blocks_card_is_its_pane_waiting_on_you_and_its_to_do_is_not() {
    let f = Fake::default();
    let (_rt, url) = serve(f.clone());
    let tmp = std::env::temp_dir().join(format!("arugula-waits-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let bin = tmp.join("agents/claude/node_modules/.bin");
    std::fs::create_dir_all(&bin).unwrap();
    // The asker works in a repo: a start from one that doesn't has its own rules (Arugula #1787).
    git(&tmp, &["init", "-q", "-b", "main"]);
    let acp = bin.join("claude-agent-acp");
    std::fs::write(&acp, format!("#!/bin/sh\nexec {PYTHON} {} \"$@\"\n", fake())).unwrap();
    std::fs::set_permissions(&acp, std::fs::Permissions::from_mode(0o755)).unwrap();
    let agents_dir = tmp.join("agents").display().to_string();
    let d = Daemon::child_in(&[], &[("ARUGULA_AGENTS_DIR", &agents_dir)], |state| enroll(state, &url));
    d.wait_for("the daemon on the relay", || f.said.lock().unwrap().iter().any(|v| v["t"] == "ops"));

    let config = json!({ "agent": "claude", "cwd": tmp, "title": "Worker", "prompt": "hello" });
    let worker = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(worker, "idle");
    let session = d.state(worker)["session_id"].as_str().expect("its session").to_owned();
    assert_eq!(needs(&d, worker), None, "nothing waits yet");
    let mcp = Mcp::bridge(&d, Some(worker));
    // Its turn is over: each place says so alike.
    let before = attention_everywhere(&d, worker);
    assert!(before.iter().all(|a| *a == before[0] && a != "needs_input"), "{before:?}");

    // It adds a to-do and no prompt is pending: all three still say what
    // they said, never needs input, with no to-do text as a why (Arugula
    // #2170). A to-do that held the pane did so before its call returned.
    let added = mcp
        .call("todo", json!({ "kind": "add", "what": "Run the migration", "why": "it needs your prod credentials" }))
        .unwrap();
    assert_eq!(added["todo"], "prp_0", "{added}");
    assert_eq!(attention_everywhere(&d, worker), before);
    assert_eq!(needs(&d, worker), None, "a to-do isn't a prompt");
    let reason = pane(&d, worker).unwrap()["reason"].clone();
    assert!(!reason.to_string().contains("Run the migration"), "{reason}");

    // A card is: its pane waits on its person, under its what.
    let asked = mcp
        .call("ask_approval", json!({ "action": "start", "issue": "#12", "why": "it's next", "project": "prj_1" }))
        .unwrap();
    assert_eq!(asked["ask"], "prp_1", "{asked}");
    d.wait_for("the card waits", || needs(&d, worker).is_some());
    let r = needs(&d, worker).unwrap();
    assert_eq!(r["kind"], "input", "{r}");
    assert_eq!(r["headline"], "Waits on you: approve starting an agent on #12", "{r}");
    assert!(r["bundle"].as_str().unwrap().starts_with(arugula_proto::WAITS_BUNDLE), "{r}");

    // The owner answers the to-do: control tells this daemon, which wakes
    // the agent with the note; the card still waits, alone.
    let done = "Your to-do \"Run the migration\" (prp_0) is done: Ada did it.\nAda's note: \"14,203 rows\"";
    f.send(json!({ "t": "op", "id": "m-1", "op": { "op": "agents.mention", "room": "prp_0", "room_name": "answer",
        "seq": 0, "author": "Arugula", "text": done, "watch": { "id": "prp_0", "session": session } } }));
    d.wait_for("its answer", || f.answer("m-1").is_some());
    assert_eq!(f.answer("m-1").unwrap()["routed"]["step"], "named");
    d.wait_for("woken with the note", || prompts(&d, worker).contains("14,203 rows"));
    d.wait(worker, "idle");
    d.wait_for("the card waits", || {
        needs(&d, worker).is_some_and(|r| r["headline"] == "Waits on you: approve starting an agent on #12")
    });

    // Another to-do, then cancelled: neither is counted with the card.
    let added = mcp.call("todo", json!({ "kind": "add", "what": "Rotate the key", "why": "it's yours" })).unwrap();
    assert_eq!(added["todo"], "prp_2", "{added}");
    let r = needs(&d, worker).unwrap();
    assert_eq!(r["headline"], "Waits on you: approve starting an agent on #12", "{r}");
    mcp.call("todo", json!({ "kind": "cancel", "id": "prp_2" })).unwrap();

    // The card is answered too: nothing waits, and the pane is the agent's
    // own again.
    let said = "Ada denied your card prp_1 (start an agent on #12 Fix the login).";
    f.send(json!({ "t": "op", "id": "m-2", "op": { "op": "agents.mention", "room": "prp_1", "room_name": "answer",
        "seq": 0, "author": "Arugula", "text": said, "watch": { "id": "prp_1", "session": session } } }));
    d.wait_for("its answer", || f.answer("m-2").is_some());
    d.wait_for("woken", || prompts(&d, worker).contains("denied your card prp_1"));
    d.wait(worker, "idle");
    d.wait_for("nothing waits", || {
        needs(&d, worker).is_none_or(|r| !r["bundle"].as_str().unwrap_or_default().starts_with("waits:"))
    });

    drop(mcp);
    drop(d);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Arugula #1466, the done-when: a to-do whose Claude Code session has
/// exited (its transcript is on this machine, in no pane) is marked Done,
/// and its answer opens an agent block on that conversation, continued,
/// with the note as its first message. A Can't starts nothing.
#[test]
fn done_on_an_ended_session_continues_its_conversation_with_the_note() {
    const ID: &str = "66666666-2222-4333-8444-555555555555";
    let f = Fake::default();
    let (_rt, url) = serve(f.clone());
    let tmp = std::env::temp_dir().join(format!("arugula-ended-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let (claude, work) = (tmp.join("claude"), tmp.join("work"));
    std::fs::create_dir_all(claude.join("sessions")).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    let bin = tmp.join("agents/claude/node_modules/.bin");
    std::fs::create_dir_all(&bin).unwrap();
    let acp = bin.join("claude-agent-acp");
    std::fs::write(&acp, format!("#!/bin/sh\nexec {PYTHON} {} \"$@\"\n", fake())).unwrap();
    std::fs::set_permissions(&acp, std::fs::Permissions::from_mode(0o755)).unwrap();
    // The conversation that added the to-do, and then exited.
    let cwd = work.display().to_string();
    let projects = claude.join("projects").join(cwd.replace(['/', '.'], "-"));
    std::fs::create_dir_all(&projects).unwrap();
    let line = |t: &str, uuid: &str, parent: Option<&str>, message: Value| {
        json!({ "type": t, "uuid": uuid, "parentUuid": parent, "sessionId": ID, "cwd": cwd, "entrypoint": "cli",
                "version": "2.1.288", "timestamp": "2026-11-26T20:00:00.000Z", "isSidechain": false,
                "message": message })
        .to_string()
    };
    let transcript = [
        line("user", "u1", None, json!({ "role": "user", "content": "migrate the users table" })),
        line(
            "assistant",
            "a1",
            Some("u1"),
            json!({ "id": "m1", "role": "assistant", "model": "claude-haiku-4-5-20251001",
                    "content": [{ "type": "text", "text": "I added a to-do for you to run it." }] }),
        ),
    ];
    std::fs::write(projects.join(format!("{ID}.jsonl")), transcript.join("\n") + "\n").unwrap();

    let env = [
        ("CLAUDE_CONFIG_DIR", claude.display().to_string()),
        ("ARUGULA_AGENTS_DIR", tmp.join("agents").display().to_string()),
    ];
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let d = Daemon::child_in(&[], &env, |state| enroll(state, &url));
    d.wait_for("the daemon on the relay", || f.said.lock().unwrap().iter().any(|v| v["t"] == "ops"));
    let panes = || d.get("/api/panes").as_array().unwrap().len();
    let before = panes();
    let answer = |id: &str, ask: &str, text: &str, first: Option<&str>| {
        let mut watch = json!({ "id": ask, "session": ID });
        if let Some(p) = first {
            watch["first_prompt"] = json!(p);
        }
        json!({ "t": "op", "id": id, "op": { "op": "agents.mention", "room": ask, "room_name": "answer",
            "seq": 0, "author": "Arugula", "text": text, "watch": watch } })
    };

    // Can't: kept on its card, and the conversation isn't started again.
    f.send(answer("m-cant", "prp_0", "Ada can't do your to-do \"Rotate the key\" (prp_0).", None));
    d.wait_for("its answer", || f.answer("m-cant").is_some());
    assert_eq!(f.answer("m-cant").unwrap()["routed"]["step"], "away");
    assert_eq!(panes(), before, "nothing opened");

    // Done, with a note: an agent block on the conversation, continued with
    // the note as its first message.
    let done = "Your to-do \"Run the migration\" (prp_1) is done: Ada did it.\nAda's note: \"14,203 rows\"";
    f.send(answer("m-done", "prp_1", done, Some("14,203 rows")));
    d.wait_for("its answer", || f.answer("m-done").is_some());
    assert_eq!(f.answer("m-done").unwrap()["routed"]["step"], "named", "{:?}", f.answer("m-done"));
    let listed = d.get("/api/conversations");
    let row = listed["conversations"].as_array().unwrap().iter().find(|c| c["id"] == ID).cloned();
    let block = row.and_then(|r| r["block"].as_u64()).expect("an agent block has the conversation");
    assert_eq!(panes(), before + 1);
    d.wait(block, "idle");
    let s = d.state(block);
    assert_eq!((&s["session_id"], &s["import"]["continued"]), (&json!(ID), &json!(true)), "{s}");
    let first: Value = serde_json::from_str(&prompts(&d, block)).unwrap();
    assert_eq!(first, json!([{ "type": "text", "text": "14,203 rows" }]), "the note alone");
    let said: Vec<String> = entries(&s).iter().filter_map(|e| e["text"].as_str().map(str::to_owned)).collect();
    let at = said.iter().position(|t| t == "Continued in Arugula").expect("continued");
    // #1821: past the note of the credential it signs in with.
    let next = said[at + 1..].iter().find(|t| !t.is_empty() && !t.starts_with("Claude Code signs in with"));
    assert_eq!(next.map(String::as_str), Some("14,203 rows"), "{said:?}");

    // Sent again (control lost the answer): it's in that block now, told once.
    f.send(answer("m-again", "prp_1", done, Some("14,203 rows")));
    d.wait_for("its answer", || f.answer("m-again").is_some());
    assert_eq!(panes(), before + 1, "one block");
    assert_eq!(entries(&d.state(block)).iter().filter(|e| e["text"] == "14,203 rows").count(), 1, "once");

    drop(d);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// A clone with the chief of staff in it, and the fake agent as the adapters
/// of Claude Code and, when `codex`, of Codex (Arugula #1586).
struct World {
    d: Daemon,
    f: Fake,
    _rt: tokio::runtime::Runtime,
    tmp: std::path::PathBuf,
    work: std::path::PathBuf,
    chief: u64,
    mcp: Mcp,
}

fn fake_adapter(agents: &Path, kind: &str, bin: &str) {
    let dir = agents.join(kind).join("node_modules/.bin");
    std::fs::create_dir_all(&dir).unwrap();
    let acp = dir.join(bin);
    std::fs::write(&acp, format!("#!/bin/sh\nexec {PYTHON} {} \"$@\"\n", fake())).unwrap();
    std::fs::set_permissions(&acp, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn world(name: &str, codex: bool) -> World {
    world_in(name, codex, false)
}

/// `clone`: this machine's home holds a clone of `acme/widgets`, for a start
/// from an asker in no repo (Arugula #1787).
fn world_in(name: &str, codex: bool, clone: bool) -> World {
    let f = Fake::default();
    let (rt, url) = serve(f.clone());
    let tmp = std::env::temp_dir().join(format!("arugula-cards-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let tmp = tmp.canonicalize().unwrap();
    git(&tmp, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
    git(&tmp, &["init", "-q", "-b", "main", "work"]);
    let work = tmp.join("work");
    git(&work, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&work, &["remote", "add", "origin", tmp.join("origin.git").to_str().unwrap()]);
    git(&work, &["push", "-q", "origin", "main"]);
    let agents = tmp.join("agents");
    fake_adapter(&agents, "claude", "claude-agent-acp");
    if codex {
        fake_adapter(&agents, "codex", "codex-acp");
    }
    let agents_dir = agents.display().to_string();
    let home = tmp.join("home");
    std::fs::create_dir_all(&home).unwrap();
    if clone {
        let bare = tmp.join("acme/widgets.git");
        git(&tmp, &["clone", "-q", "--bare", work.to_str().unwrap(), bare.to_str().unwrap()]);
        git(&tmp, &["clone", "-q", bare.to_str().unwrap(), home.join("dev/acme/widgets").to_str().unwrap()]);
    }
    let home_dir = home.display().to_string();
    // Arugula #1934: Claude Code's conversations, for a terminal's session's
    // name: "Board lead" is `sess-lead`'s.
    let claude = tmp.join("claude");
    let projects = claude.join("projects/-work");
    std::fs::create_dir_all(&projects).unwrap();
    let line = |v: Value| format!("{v}\n");
    std::fs::write(
        projects.join("sess-lead.jsonl"),
        line(json!({ "type": "user", "uuid": "u1", "parentUuid": null, "sessionId": "sess-lead", "cwd": work,
                     "timestamp": "2026-12-04T10:00:00.000Z", "isSidechain": false,
                     "message": { "role": "user", "content": "lead the board" } }))
            + &line(json!({ "type": "ai-title", "aiTitle": "Board lead", "sessionId": "sess-lead" })),
    )
    .unwrap();
    // Another project's session that shares the name.
    std::fs::write(
        projects.join("sess-twin.jsonl"),
        line(json!({ "type": "user", "uuid": "u1", "parentUuid": null, "sessionId": "sess-twin", "cwd": work,
                     "timestamp": "2026-12-04T10:00:00.000Z", "isSidechain": false,
                     "message": { "role": "user", "content": "lead another board" } }))
            + &line(json!({ "type": "ai-title", "aiTitle": "Board lead", "sessionId": "sess-twin" })),
    )
    .unwrap();
    let claude_dir = claude.display().to_string();
    let mut env = vec![("ARUGULA_AGENTS_DIR", agents_dir.as_str()), ("CLAUDE_CONFIG_DIR", claude_dir.as_str())];
    if clone {
        env.push(("HOME", home_dir.as_str()));
    }
    let d = Daemon::child_in(&[], &env, |state| enroll(state, &url));
    d.wait_for("the daemon on the relay", || f.said.lock().unwrap().iter().any(|v| v["t"] == "ops"));
    let config = json!({ "agent": "acp", "command": [PYTHON, fake()], "cwd": work, "title": "Chief of staff",
        "prompt": "hello" });
    let chief = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(chief, "idle");
    let mcp = Mcp::bridge(&d, Some(chief));
    World { d, f, _rt: rt, tmp, work, chief, mcp }
}

impl World {
    /// The person approves card `ask`, as control tells this machine.
    fn approve(&self, id: &str, op: Value) -> Value {
        let mut op = op;
        op["op"] = json!("agents.approved");
        op["project"] = json!("prj_1");
        op["session"] = json!("Chief of staff");
        op["pane"] = json!(self.chief);
        self.f.send(json!({ "t": "op", "id": id, "op": op }));
        self.d.wait_for("its answer", || self.f.answer(id).is_some());
        self.f.answer(id).unwrap()
    }

    fn cards(&self) -> usize {
        self.f.asked("POST /api/daemon/projects/prj_1/proposals").len()
    }
}

#[test]
fn an_approved_task_opens_a_codex_block_in_auto_mode_with_the_prompt_in_its_own_worktree() {
    let w = world("task", true);
    let (d, f, mcp) = (&w.d, &w.f, &w.mcp);
    let before = d.get("/api/panes").as_array().unwrap().len();
    let asked = mcp
        .call(
            "ask_approval",
            json!({ "action": "task", "prompt": "Read the Doc and give a second take", "agent": "codex",
                "doc": "pdc_9", "board": "brd_1", "why": "a second model's take", "project": "prj_1" }),
        )
        .unwrap();
    assert_eq!(asked["ask"], "prp_0", "{asked}");
    let card = &f.asked("POST /api/daemon/projects/prj_1/proposals")[0];
    assert_eq!(
        card["proposal"],
        json!({ "action": "task", "prompt": "Read the Doc and give a second take", "agent": "codex",
            "board": "brd_1", "doc": "pdc_9", "why": "a second model's take" }),
        "{card}"
    );
    assert_eq!(d.get("/api/panes").as_array().unwrap().len(), before, "nothing started by asking");

    let a = w.approve(
        "task-1",
        json!({ "ask": "prp_0", "action": "task", "agent": "codex", "board": "brd_1", "doc": "pdc_9",
            "prompt": "Read the Doc and give a second take" }),
    );
    assert_eq!(a["answer"], "approved", "{a}");
    let block = a["block"].as_u64().unwrap();
    assert!(a["said"].as_str().unwrap().starts_with(&format!("started a codex task, agent block %{block}")), "{a}");
    let p = pane(d, block).expect("the new block");
    assert_eq!(p["session_name"], "task-prp_0", "a tab of its own: {p}");
    let b = d.get(&format!("/api/blocks/{block}"));
    let s = &b["state"];
    assert_eq!(s["agent"], "codex", "{b}");
    assert_eq!(s["title"], "Task · Read the Doc and give a", "{b}");
    assert_eq!(s["permission_mode"], "auto", "{b}");
    // Codex: no Claude Code allow list, no Claude Code settings.
    assert_eq!((&s["allow"], &s["user_settings"]), (&json!([]), &json!(false)), "{b}");
    // In a worktree of its own: the asker's checkout is never its cwd, and
    // is left as it was.
    let cwd = s["cwd"].as_str().unwrap();
    assert_eq!(s["worktree"], cwd, "{b}");
    assert!(cwd != w.work.to_str().unwrap() && cwd.contains("worktrees") && Path::new(cwd).is_dir(), "{cwd}");
    assert_eq!(git(Path::new(cwd), &["branch", "--show-current"]), "task/prp_0");
    assert!(a["said"].as_str().unwrap().contains("(task/prp_0)"), "{a}");
    assert_eq!(git(&w.work, &["branch", "--show-current"]), "main", "the asker's branch");
    assert_eq!(git(&w.work, &["status", "--porcelain", "--untracked-files=no"]), "", "the asker's checkout");
    d.wait(block, "idle");
    let told = prompts(d, block);
    assert!(told.contains("This task is for board brd_1."), "{told}");
    assert!(told.contains("This task is for Doc pdc_9: read it with doc read."), "{told}");
    assert!(told.contains("Read the Doc and give a second take"), "{told}");
    assert!(told.contains("post your result in board brd_1's thread with post_thread"), "{told}");
    let _ = std::fs::remove_dir_all(&w.tmp);
}

#[test]
fn a_task_without_a_prompt_or_with_another_agent_is_refused() {
    let w = world("refused", true);
    let (d, mcp) = (&w.d, &w.mcp);
    let before = d.get("/api/panes").as_array().unwrap().len();
    // Refused at ask_approval, before control hears of it.
    for agent in ["acp", "gpt"] {
        let why = mcp
            .call(
                "ask_approval",
                json!({ "action": "task", "prompt": "p", "agent": agent, "why": "x", "project": "prj_1" }),
            )
            .unwrap_err();
        assert!(why.contains("no ACP agent named") && why.contains("none are set up"), "{why}");
        let why = mcp
            .call("ask_approval", json!({ "action": "start", "issue": "#12", "agent": agent, "why": "x" }))
            .unwrap_err();
        assert!(why.contains("no ACP agent named"), "{why}");
    }
    let why = mcp.call("ask_approval", json!({ "action": "task", "prompt": " ", "why": "x" })).unwrap_err();
    assert!(why.contains("task needs prompt"), "{why}");
    assert_eq!(w.cards(), 0, "no card reached control");
    // An approval that arrives with no prompt, or an agent this machine
    // doesn't start from a card, starts nothing.
    let a = w.approve("t-empty", json!({ "ask": "prp_5", "action": "task", "agent": "codex", "prompt": "  " }));
    assert_eq!(a["answer"], "failed", "{a}");
    assert!(a["error"].as_str().unwrap().contains("a task names its prompt"), "{a}");
    let a = w.approve("t-acp", json!({ "ask": "prp_6", "action": "task", "agent": "acp", "prompt": "p" }));
    assert_eq!(a["answer"], "failed", "{a}");
    assert!(a["error"].as_str().unwrap().contains("acp isn't set up on "), "{a}");
    // An older daemon's line for a card it doesn't know, kept clear.
    let a = w.approve("t-odd", json!({ "ask": "prp_7", "action": "launch" }));
    assert!(a["error"].as_str().unwrap().contains("start, task, close or run_board"), "{a}");
    assert_eq!(d.get("/api/panes").as_array().unwrap().len(), before, "nothing opened");
    let _ = std::fs::remove_dir_all(&w.tmp);
}

#[test]
fn an_approved_start_with_codex_opens_a_codex_block_on_the_issue_in_a_worktree() {
    let w = world("codex-start", true);
    let d = &w.d;
    let a = w.approve(
        "start-codex",
        json!({ "ask": "prp_0", "action": "start", "agent": "codex",
            "issue": { "id": "iss_12", "number": 12, "title": "Fix the login" } }),
    );
    assert_eq!(a["answer"], "approved", "{a}");
    let block = a["block"].as_u64().unwrap();
    let b = d.get(&format!("/api/blocks/{block}"));
    let s = &b["state"];
    assert_eq!((&s["agent"], &s["permission_mode"]), (&json!("codex"), &json!("auto")), "{b}");
    assert_eq!((&s["allow"], &s["user_settings"]), (&json!([]), &json!(false)), "{b}");
    assert_eq!(s["work"], json!({ "issue": "#12", "project": "prj_1" }), "{b}");
    let cwd = s["cwd"].as_str().unwrap();
    assert_eq!(s["worktree"], cwd, "{b}");
    assert!(cwd != w.work.to_str().unwrap(), "{cwd}");
    assert_eq!(git(Path::new(cwd), &["branch", "--show-current"]), "feat/12-fix-the-login");
    d.wait(block, "idle");
    let told = prompts(d, block);
    assert!(
        told.contains("You lead that issue's thread") && told.contains("Work on #12, \\\"Fix the login\\\"."),
        "{told}"
    );
    let _ = std::fs::remove_dir_all(&w.tmp);
}

#[test]
fn a_card_for_codex_fails_saying_so_where_codex_isnt_set_up() {
    let w = world("no-codex", false);
    let d = &w.d;
    let before = d.get("/api/panes").as_array().unwrap().len();
    let task = w.approve("nc-task", json!({ "ask": "prp_0", "action": "task", "agent": "codex", "prompt": "p" }));
    assert_eq!(task["answer"], "failed", "{task}");
    assert!(task["error"].as_str().unwrap().starts_with("Codex isn't set up on "), "{task}");
    let start = w.approve(
        "nc-start",
        json!({ "ask": "prp_1", "action": "start", "agent": "codex",
            "issue": { "id": "iss_12", "number": 12, "title": "Fix the login" } }),
    );
    assert_eq!(start["answer"], "failed", "{start}");
    assert!(start["error"].as_str().unwrap().starts_with("Codex isn't set up on "), "{start}");
    assert_eq!(d.get("/api/panes").as_array().unwrap().len(), before, "nothing opened");
    // Claude Code, with no agent named, still starts.
    let ok = w.approve("nc-claude", json!({ "ask": "prp_2", "action": "task", "prompt": "look it up" }));
    assert_eq!(ok["answer"], "approved", "{ok}");
    let b = d.get(&format!("/api/blocks/{}", ok["block"]));
    assert_eq!(b["state"]["agent"], "claude", "{b}");
    assert_eq!(b["state"]["user_settings"], true, "{b}");
    let _ = std::fs::remove_dir_all(&w.tmp);
}

/// The fake ACP agent as a person would type its command line in Settings.
fn fake_command() -> String {
    format!("'{PYTHON}' '{}'", fake())
}

#[test]
fn an_approved_task_with_a_named_acp_agent_opens_an_acp_block_running_its_command() {
    let w = world("named", false);
    let (d, f, mcp) = (&w.d, &w.f, &w.mcp);
    let command = fake_command();
    let listed = d.post("/api/agents/acp", json!({ "name": "fakey", "command": command }));
    assert_eq!(listed, json!({ "agents": [{ "name": "fakey", "command": command }] }));
    assert_eq!(d.get("/api/agents/acp"), listed);
    // Only a short slug that isn't claude or codex, once.
    for bad in [json!({ "name": "Fakey 2", "command": "x" }), json!({ "name": "codex", "command": "x" })] {
        assert_eq!(d.raw("POST", "/api/agents/acp", Some(bad)).0, 400);
    }
    assert_eq!(d.raw("POST", "/api/agents/acp", Some(json!({ "name": "fakey", "command": "x" }))).0, 400);

    let asked = mcp
        .call(
            "ask_approval",
            json!({ "action": "task", "prompt": "Say hi", "agent": "fakey", "why": "a third model", "project": "prj_1" }),
        )
        .unwrap();
    assert_eq!(asked["ask"], "prp_0", "{asked}");
    let card = &f.asked("POST /api/daemon/projects/prj_1/proposals")[0];
    assert_eq!(card["proposal"]["agent"], "fakey", "{card}");

    let a = w.approve("named-1", json!({ "ask": "prp_0", "action": "task", "agent": "fakey", "prompt": "Say hi" }));
    assert_eq!(a["answer"], "approved", "{a}");
    let block = a["block"].as_u64().unwrap();
    assert!(a["said"].as_str().unwrap().starts_with(&format!("started a fakey task, agent block %{block}")), "{a}");
    let b = d.get(&format!("/api/blocks/{block}"));
    let s = &b["state"];
    assert_eq!((&s["agent"], &s["permission_mode"]), (&json!("acp"), &json!("auto")), "{b}");
    // It runs its configured command: the process says so.
    let ps = std::process::Command::new("ps")
        .args(["-o", "command=", "-p", &s["pid"].as_u64().unwrap().to_string()])
        .output()
        .unwrap();
    let ran = String::from_utf8_lossy(&ps.stdout).into_owned();
    assert!(ran.contains(&fake()), "its configured command: {ran:?} {b}");
    // No Claude Code allow list or settings on an ACP agent.
    assert_eq!((&s["allow"], &s["user_settings"]), (&json!([]), &json!(false)), "{b}");
    d.wait(block, "idle");
    assert!(prompts(d, block).contains("Say hi"));

    // A start names it the same way, on the issue.
    let a = w.approve(
        "named-2",
        json!({ "ask": "prp_1", "action": "start", "agent": "fakey",
            "issue": { "id": "iss_12", "number": 12, "title": "Fix the login" } }),
    );
    assert_eq!(a["answer"], "approved", "{a}");
    assert!(a["said"].as_str().unwrap().contains("#12 (fakey)"), "{a}");
    let _ = std::fs::remove_dir_all(&w.tmp);
}

#[test]
fn a_card_for_a_named_acp_agent_removed_since_fails_and_a_command_never_goes_on_a_card() {
    let w = world("named-gone", false);
    let (d, mcp) = (&w.d, &w.mcp);
    d.post("/api/agents/acp", json!({ "name": "fakey", "command": fake_command() }));
    let asked = mcp
        .call(
            "ask_approval",
            json!({ "action": "task", "prompt": "p", "agent": "fakey", "why": "x", "project": "prj_1" }),
        )
        .unwrap();
    assert_eq!(asked["ask"], "prp_0", "{asked}");
    let (status, _) = d.raw("DELETE", "/api/agents/acp/fakey", None);
    assert_eq!(status, 200);
    assert_eq!(d.get("/api/agents/acp"), json!({ "agents": [] }));
    let before = d.get("/api/panes").as_array().unwrap().len();
    let a = w.approve("gone-1", json!({ "ask": "prp_0", "action": "task", "agent": "fakey", "prompt": "p" }));
    assert_eq!(a["answer"], "failed", "{a}");
    assert!(a["error"].as_str().unwrap().starts_with("fakey isn't set up on "), "{a}");
    assert!(a["error"].as_str().unwrap().ends_with(" any more"), "{a}");
    assert_eq!(d.get("/api/panes").as_array().unwrap().len(), before, "nothing opened");
    // A command line is refused where the card is asked, and an unknown
    // name lists this machine's.
    d.post("/api/agents/acp", json!({ "name": "other", "command": "other --acp" }));
    for agent in ["gemini --acp", "/usr/bin/gemini"] {
        let why = mcp
            .call(
                "ask_approval",
                json!({ "action": "task", "prompt": "p", "agent": agent, "why": "x", "project": "prj_1" }),
            )
            .unwrap_err();
        assert!(why.contains("never a command") && why.contains("Settings"), "{why}");
    }
    let why = mcp
        .call(
            "ask_approval",
            json!({ "action": "task", "prompt": "p", "agent": "gemini", "why": "x", "project": "prj_1" }),
        )
        .unwrap_err();
    assert!(why.contains("\"gemini\"") && why.contains("other"), "{why}");
    assert_eq!(w.cards(), 1, "only the first card reached control");
    let _ = std::fs::remove_dir_all(&w.tmp);
}

/// Arugula #1742: where the asker works is found by its pane, here, never
/// by a name that drifts (a machine renamed, a tab retitled).
#[test]
fn a_task_approved_after_a_rename_starts_for_the_asker_still_running() {
    let w = world("renamed", true);
    let mut op = json!({ "ask": "prp_0", "action": "task", "prompt": "Look it over" });
    op["op"] = json!("agents.approved");
    op["project"] = json!("prj_1");
    // The name the card was made under is no longer the block's.
    op["session"] = json!("Chief of staff on renamed-machine");
    op["pane"] = json!(w.chief);
    w.f.send(json!({ "t": "op", "id": "t-renamed", "op": op }));
    w.d.wait_for("its answer", || w.f.answer("t-renamed").is_some());
    let a = w.f.answer("t-renamed").unwrap();
    assert_eq!(a["answer"], "approved", "{a}");
    let _ = std::fs::remove_dir_all(&w.tmp);
}

#[test]
fn a_task_from_a_block_in_a_directory_that_is_no_repo_starts_there() {
    let w = world("no-repo", true);
    let plain = w.tmp.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let config =
        json!({ "agent": "acp", "command": [PYTHON, fake()], "cwd": plain, "title": "Scratch", "prompt": "hi" });
    let asker = w.d.open_with(json!({ "type": "agent", "config": config }));
    w.d.wait(asker, "idle");
    let mut op = json!({ "ask": "prp_0", "action": "task", "prompt": "Look it over" });
    op["op"] = json!("agents.approved");
    op["project"] = json!("prj_1");
    op["session"] = json!("Scratch");
    op["pane"] = json!(asker);
    w.f.send(json!({ "t": "op", "id": "t-plain", "op": op }));
    w.d.wait_for("its answer", || w.f.answer("t-plain").is_some());
    let a = w.f.answer("t-plain").unwrap();
    assert_eq!(a["answer"], "approved", "{a}");
    let block = a["block"].as_u64().unwrap();
    let cwd = w.d.get(&format!("/api/blocks/{block}"))["state"]["cwd"].as_str().unwrap().to_owned();
    assert_eq!(Path::new(&cwd).canonicalize().unwrap(), plain.canonicalize().unwrap(), "{cwd}");
    let _ = std::fs::remove_dir_all(&w.tmp);
}

/// Arugula #1787: a chief of staff in a directory that is no repo, and this
/// machine's clone of the project's repo. The asker "Scratch" is in the plain
/// directory; control says the project links `repos`.
fn scratch_asker(w: &World, repos: &[&str]) -> u64 {
    *w.f.repos.lock().unwrap() = repos.iter().map(|r| (*r).to_owned()).collect();
    let plain = w.tmp.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let config =
        json!({ "agent": "acp", "command": [PYTHON, fake()], "cwd": plain, "title": "Scratch", "prompt": "hi" });
    let asker = w.d.open_with(json!({ "type": "agent", "config": config }));
    w.d.wait(asker, "idle");
    asker
}

#[test]
fn a_start_from_a_chief_of_staff_outside_a_repo_starts_in_a_worktree_of_the_projects_clone() {
    let w = world_in("start-no-repo", true, true);
    let asker = scratch_asker(&w, &["acme/widgets"]);
    let ask = Mcp::bridge(&w.d, Some(asker));
    let out = ask
        .call("ask_approval", json!({ "action": "start", "issue": "#12", "why": "it's next", "project": "prj_1" }))
        .unwrap();
    assert!(out.to_string().contains("Asked for approval"), "{out}");
    let sent = &w.f.asked("POST /api/daemon/projects/prj_1/proposals")[0];
    assert_eq!(sent["proposal"]["repo"], "acme/widgets", "the card names the clone: {sent}");
    let mut op = json!({ "ask": "prp_0", "action": "start",
        "issue": { "id": "iss_12", "number": 12, "title": "Fix the login" } });
    op["op"] = json!("agents.approved");
    op["project"] = json!("prj_1");
    op["session"] = json!("Scratch");
    op["pane"] = json!(asker);
    w.f.send(json!({ "t": "op", "id": "s-plain", "op": op }));
    w.d.wait_for("its answer", || w.f.answer("s-plain").is_some());
    let a = w.f.answer("s-plain").unwrap();
    assert_eq!(a["answer"], "approved", "{a}");
    let block = a["block"].as_u64().unwrap();
    let b = w.d.get(&format!("/api/blocks/{block}"));
    let cwd = b["state"]["cwd"].as_str().unwrap();
    assert_eq!(b["state"]["worktree"], cwd, "{b}");
    assert_ne!(Path::new(cwd).canonicalize().unwrap(), w.tmp.join("plain").canonicalize().unwrap(), "{cwd}");
    let top = git(Path::new(cwd), &["rev-parse", "--path-format=absolute", "--git-common-dir"]);
    let clone = w.tmp.join("home/dev/acme/widgets/.git");
    assert_eq!(Path::new(&top).canonicalize().unwrap(), clone.canonicalize().unwrap(), "{top}");
    assert_eq!(git(Path::new(cwd), &["branch", "--show-current"]), "feat/12-fix-the-login");
    let _ = std::fs::remove_dir_all(&w.tmp);
}

#[test]
fn a_start_from_outside_a_repo_with_no_clone_here_is_refused_when_asked_and_raises_no_card() {
    let w = world("start-no-clone", true);
    let asker = scratch_asker(&w, &[]);
    let ask = Mcp::bridge(&w.d, Some(asker));
    let err = ask
        .call("ask_approval", json!({ "action": "start", "issue": "#12", "why": "it's next", "project": "prj_1" }))
        .unwrap_err();
    assert!(
        err.contains(" has no clone of the project's repo, and you work in no repo, so the card wasn't raised"),
        "{err}"
    );
    assert_eq!(w.cards(), 0, "no card reached control");
    let _ = std::fs::remove_dir_all(&w.tmp);
}

#[test]
fn a_task_from_a_session_that_is_gone_says_it_isnt_running() {
    let w = world("gone", true);
    let mut op = json!({ "ask": "prp_0", "action": "task", "prompt": "Look it over" });
    op["op"] = json!("agents.approved");
    op["project"] = json!("prj_1");
    op["session"] = json!("Closed long ago");
    op["pane"] = json!(9999);
    w.f.send(json!({ "t": "op", "id": "t-gone", "op": op }));
    w.d.wait_for("its answer", || w.f.answer("t-gone").is_some());
    let a = w.f.answer("t-gone").unwrap();
    assert_eq!(a["answer"], "failed", "{a}");
    assert!(a["error"].as_str().unwrap().contains("Closed long ago isn't running on "), "{a}");
    let _ = std::fs::remove_dir_all(&w.tmp);
}

/// Arugula #1934: a board's lead running in a terminal, Claude Code with
/// Arugula's hooks, not an agent block. Its hooks name its conversation,
/// whose title is its session's name.
fn hooked_terminal(w: &World) -> u64 {
    hooked_in(w, &w.work, "sess-lead", None)
}

/// A terminal in `cwd` whose hooks name conversation `sid`, in a tab of its
/// own (`tab`).
fn hooked_in(w: &World, cwd: &Path, sid: &str, tab: Option<&str>) -> u64 {
    // Claude Code in front of the pane, as its hooks expect: one that's gone
    // holds no conversation.
    let claude = w.tmp.join("bin/claude");
    if !claude.exists() {
        std::fs::create_dir_all(claude.parent().unwrap()).unwrap();
        std::fs::write(&claude, "#!/bin/bash\nwhile true; do sleep 1; done\n").unwrap();
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let run = json!({ "command": "exec bash --norc", "cwd": cwd, "session": tab });
    let pane = w.d.post("/api/run", run)["pane"].as_u64().unwrap();
    w.d.wait_for("the shell", || pane_of(&w.d, pane)["running"] == true);
    std::thread::sleep(std::time::Duration::from_millis(500));
    w.d.post(&format!("/api/panes/{pane}/send"), json!({ "text": claude.display().to_string(), "enter": true }));
    w.d.wait_for("claude in front", || pane_of(&w.d, pane)["unhooked"] == true);
    let start = json!({ "hook_event_name": "SessionStart", "session_id": sid, "cwd": cwd });
    let (status, body) = w.d.raw("POST", &format!("/api/panes/{pane}/hook"), Some(start));
    assert_eq!(status, 200, "{body}");
    w.d.wait_for("its cwd", || pane_of(&w.d, pane)["cwd"].as_str().is_some());
    w.d.wait_for("hooked", || pane_of(&w.d, pane)["unhooked"] != true);
    pane
}

fn pane_of(d: &Daemon, id: u64) -> Value {
    pane(d, id).unwrap_or_default()
}

/// The person approves card `ask` that `session` in `pane` asked for.
fn approve_from(w: &World, id: &str, session: &str, pane: u64, op: Value) -> Value {
    let mut op = op;
    op["op"] = json!("agents.approved");
    op["project"] = json!("prj_1");
    op["session"] = json!(session);
    op["pane"] = json!(pane);
    w.f.send(json!({ "t": "op", "id": id, "op": op }));
    w.d.wait_for("its answer", || w.f.answer(id).is_some());
    w.f.answer(id).unwrap()
}

#[test]
fn a_task_and_a_start_asked_from_a_terminal_with_hooks_launch_when_approved() {
    let w = world("hooked", true);
    let lead = hooked_terminal(&w);
    let ask = Mcp::bridge(&w.d, Some(lead));
    let asked = ask
        .call(
            "ask_approval",
            json!({ "action": "task", "prompt": "Look it over", "why": "a review", "project": "prj_1" }),
        )
        .unwrap();
    assert_eq!(asked["ask"], "prp_0", "{asked}");
    let card = &w.f.asked("POST /api/daemon/projects/prj_1/proposals")[0];
    assert_eq!((&card["session"], &card["pane"]), (&json!("Board lead"), &json!(lead)), "{card}");

    let a = approve_from(
        &w,
        "t-hooked",
        "Board lead",
        lead,
        json!({ "ask": "prp_0", "action": "task",
        "prompt": "Look it over" }),
    );
    assert_eq!(a["answer"], "approved", "{a}");
    let block = a["block"].as_u64().unwrap();
    let cwd = w.d.get(&format!("/api/blocks/{block}"))["state"]["cwd"].as_str().unwrap().to_owned();
    let top = git(Path::new(&cwd), &["rev-parse", "--path-format=absolute", "--git-common-dir"]);
    assert_eq!(Path::new(&top).canonicalize().unwrap(), w.work.join(".git").canonicalize().unwrap(), "{top}");
    assert_eq!(git(Path::new(&cwd), &["branch", "--show-current"]), "task/prp_0");

    // A start, and one asked under a name the session no longer goes by:
    // its pane finds it.
    let a = approve_from(
        &w,
        "s-hooked",
        "Board lead on old-name",
        lead,
        json!({ "ask": "prp_1",
        "action": "start", "issue": { "id": "iss_12", "number": 12, "title": "Fix the login" } }),
    );
    assert_eq!(a["answer"], "approved", "{a}");
    let block = a["block"].as_u64().unwrap();
    let cwd = w.d.get(&format!("/api/blocks/{block}"))["state"]["cwd"].as_str().unwrap().to_owned();
    assert_eq!(git(Path::new(&cwd), &["branch", "--show-current"]), "feat/12-fix-the-login");

    // Its pane gone (a card from before a restart, say): found by its name.
    let a = approve_from(
        &w,
        "t-named",
        "Board lead",
        9999,
        json!({ "ask": "prp_2", "action": "task",
        "prompt": "Again" }),
    );
    assert_eq!(a["answer"], "approved", "{a}");
    let _ = std::fs::remove_dir_all(&w.tmp);
}

/// The tab of `pane` goes in `project`, as its session's menu puts it.
fn put_in(w: &World, pane: u64, project: &str) {
    let session = pane_of(&w.d, pane)["session"].clone();
    let set = json!({ "op": "set_session_project", "session": session,
        "project": { "id": project, "name": project } });
    let msg = json!({ "type": "intent", "id": 1, "intent": set }).to_string();
    w._rt.block_on(async {
        let (mut ws, _) = tokio_tungstenite::connect_async(w.d.ws("/ws")).await.unwrap();
        ws.send(tokio_tungstenite::tungstenite::Message::Text(msg.into())).await.unwrap();
    });
    w.d.wait_for("its project", || pane_of(&w.d, pane)["session_project"]["id"] == project);
}

/// Its pane gone, an asker is found by name only in the card's project:
/// never another project's session that shares the name.
#[test]
fn an_asker_found_by_name_is_the_one_in_the_cards_project() {
    let w = world("twins", true);
    let other = w.tmp.join("other");
    std::fs::create_dir_all(&other).unwrap();
    // The other project's first, so a match by name alone would take it.
    let twin = hooked_in(&w, &other, "sess-twin", Some("twin"));
    put_in(&w, twin, "prj_2");
    let lead = hooked_in(&w, &w.work, "sess-lead", Some("lead"));
    put_in(&w, lead, "prj_1");
    let a = approve_from(
        &w,
        "t-twins",
        "Board lead",
        9999,
        json!({ "ask": "prp_0", "action": "task",
        "prompt": "Look it over" }),
    );
    assert_eq!(a["answer"], "approved", "{a}");
    let block = a["block"].as_u64().unwrap();
    let cwd = w.d.get(&format!("/api/blocks/{block}"))["state"]["cwd"].as_str().unwrap().to_owned();
    let top = git(Path::new(&cwd), &["rev-parse", "--path-format=absolute", "--git-common-dir"]);
    assert_eq!(Path::new(&top).canonicalize().unwrap(), w.work.join(".git").canonicalize().unwrap(), "{top}");

    // Only the other project's of that name: none to start for.
    w.d.post(&format!("/api/panes/{lead}/close"), json!({}));
    w.d.wait_for("the lead closed", || pane(&w.d, lead).is_none());
    let a = approve_from(
        &w,
        "t-twin",
        "Board lead",
        9999,
        json!({ "ask": "prp_1", "action": "task",
        "prompt": "Look it over" }),
    );
    assert_eq!(a["answer"], "failed", "{a}");
    assert!(a["error"].as_str().unwrap().contains("Board lead isn't running on "), "{a}");
    let _ = std::fs::remove_dir_all(&w.tmp);
}

/// A chief of staff started with no directory of its own (it runs in the
/// agent's home).
fn homeless_chief(w: &World, repos: &[&str]) -> u64 {
    *w.f.repos.lock().unwrap() = repos.iter().map(|r| (*r).to_owned()).collect();
    let config = json!({ "agent": "acp", "command": [PYTHON, fake()], "title": "Chief of staff · prj_1",
        "prompt": "hi" });
    let chief = w.d.open_with(json!({ "type": "agent", "config": config }));
    w.d.wait(chief, "idle");
    chief
}

#[test]
fn a_card_from_a_chief_of_staff_with_no_directory_says_whats_missing_or_starts_in_the_clone() {
    let w = world("homeless", true);
    let chief = homeless_chief(&w, &[]);
    let a = approve_from(
        &w,
        "t-none",
        "Chief of staff · prj_1",
        chief,
        json!({ "ask": "prp_0", "action": "task",
        "prompt": "Look it over" }),
    );
    assert_eq!(a["answer"], "failed", "{a}");
    let error = a["error"].as_str().unwrap();
    assert!(
        error.contains("Chief of staff · prj_1 has no directory of its own, and ")
            && error.contains(" has no clone of the project's repo for the task: clone it there, then ask again"),
        "{error}"
    );
    assert!(!error.contains("isn't running"), "{error}");
    let a = approve_from(
        &w,
        "s-none",
        "Chief of staff · prj_1",
        chief,
        json!({ "ask": "prp_1", "action": "start",
        "issue": { "id": "iss_12", "number": 12, "title": "Fix the login" } }),
    );
    assert_eq!(a["answer"], "failed", "{a}");
    let error = a["error"].as_str().unwrap();
    assert!(error.contains("has no directory of its own") && error.contains("for its worktree"), "{error}");
    let _ = std::fs::remove_dir_all(&w.tmp);

    // With this machine's clone of the project's repo, a task starts in a
    // worktree of it.
    let w = world_in("homeless-clone", true, true);
    let chief = homeless_chief(&w, &["acme/widgets"]);
    let a = approve_from(
        &w,
        "t-clone",
        "Chief of staff · prj_1",
        chief,
        json!({ "ask": "prp_0", "action": "task",
        "prompt": "Look it over" }),
    );
    assert_eq!(a["answer"], "approved", "{a}");
    let block = a["block"].as_u64().unwrap();
    let cwd = w.d.get(&format!("/api/blocks/{block}"))["state"]["cwd"].as_str().unwrap().to_owned();
    let top = git(Path::new(&cwd), &["rev-parse", "--path-format=absolute", "--git-common-dir"]);
    let clone = w.tmp.join("home/dev/acme/widgets/.git");
    assert_eq!(Path::new(&top).canonicalize().unwrap(), clone.canonicalize().unwrap(), "{top}");
    let _ = std::fs::remove_dir_all(&w.tmp);
}

#[test]
fn a_start_approved_from_outside_a_repo_with_no_clone_says_theres_nowhere_for_its_worktree() {
    let w = world("start-nowhere", true);
    let asker = scratch_asker(&w, &["acme/widgets"]);
    let a = approve_from(
        &w,
        "s-nowhere",
        "Scratch",
        asker,
        json!({ "ask": "prp_0", "action": "start",
        "issue": { "id": "iss_12", "number": 12, "title": "Fix the login" } }),
    );
    assert_eq!(a["answer"], "failed", "{a}");
    let error = a["error"].as_str().unwrap();
    assert!(error.starts_with("Scratch works in no repo ("), "{error}");
    assert!(error.contains(" has no clone of acme/widgets for its worktree"), "{error}");
    let _ = std::fs::remove_dir_all(&w.tmp);
}

/// Arugula #1743: an approved close of an agent block closes the display
/// blocks it opened too, and keeps a terminal it started.
#[test]
fn an_approved_close_takes_the_display_blocks_the_agent_opened() {
    let f = Fake::default();
    let (_rt, url) = serve(f.clone());
    let d = Daemon::child_in(&[], &[], |state| enroll(state, &url));
    d.wait_for("the daemon on the relay", || f.said.lock().unwrap().iter().any(|v| v["t"] == "ops"));
    let agent = |title: &str| {
        let config = json!({ "agent": "acp", "command": [PYTHON, fake()], "cwd": d.sessions, "title": title,
            "prompt": "hello" });
        let a = d.open_with(json!({ "type": "agent", "config": config }));
        d.wait(a, "idle");
        a
    };
    let (chief, worker) = (agent("Chief of staff"), agent("worker"));
    let file = d.sessions.join("opened.txt");
    std::fs::write(&file, "one\n").unwrap();
    // Through the agent's own token, as it opens them.
    let open = |tool: &str, args: Value| super::mcp::agent_mcp(&d, worker, tool, args).unwrap();
    let shown: Vec<u64> =
        (0..2).map(|_| open("show", json!({ "kind": "file", "path": file }))["block"].as_u64().unwrap()).collect();
    let shell = open("run", json!({ "command": "sleep 300" }))["pane"].as_u64().unwrap();

    f.send(json!({ "t": "op", "id": "approve-1", "op": { "op": "agents.approved", "ask": "prp_1",
        "project": "prj_1", "action": "close", "session": "Chief of staff", "pane": chief, "blocks": [worker] } }));
    d.wait_for("its answer", || f.answer("approve-1").is_some());
    let a = f.answer("approve-1").unwrap();
    assert_eq!(a["answer"], "approved", "{a}");
    assert!(a["said"].as_str().unwrap().contains("and the 2 blocks it opened"), "{a}");
    assert!(pane(&d, worker).is_none() && shown.iter().all(|&b| pane(&d, b).is_none()), "closed");
    assert!(pane(&d, shell).is_some(), "its terminal stays");
}

/// Arugula #1776: an approved start launches for the block that asked, by
/// its pane, though its name drifted (its machine renamed) and another block
/// here still goes by the name the card was made under: never in that one's
/// directory.
#[test]
fn a_start_approved_after_a_rename_launches_for_the_asking_block_not_one_left_with_its_old_name() {
    let w = world("rename-start", false);
    let old = w.tmp.join("old");
    std::fs::create_dir_all(&old).unwrap();
    let config = json!({ "agent": "acp", "command": [PYTHON, fake()], "cwd": old, "title": "Chief of staff on old-name",
        "prompt": "hi" });
    let stale = w.d.open_with(json!({ "type": "agent", "config": config }));
    w.d.wait(stale, "idle");
    let mut op = json!({ "ask": "prp_0", "action": "start",
        "issue": { "id": "iss_12", "number": 12, "title": "Fix the login" } });
    op["op"] = json!("agents.approved");
    op["project"] = json!("prj_1");
    op["session"] = json!("Chief of staff on old-name");
    op["pane"] = json!(w.chief);
    w.f.send(json!({ "t": "op", "id": "s-renamed", "op": op }));
    w.d.wait_for("its answer", || w.f.answer("s-renamed").is_some());
    let a = w.f.answer("s-renamed").unwrap();
    assert_eq!(a["answer"], "approved", "{a}");
    let block = a["block"].as_u64().unwrap();
    let cwd = w.d.get(&format!("/api/blocks/{block}"))["state"]["cwd"].as_str().unwrap().to_owned();
    assert_eq!(git(Path::new(&cwd), &["branch", "--show-current"]), "feat/12-fix-the-login", "{cwd}");
    let common = git(Path::new(&cwd), &["rev-parse", "--path-format=absolute", "--git-common-dir"]);
    assert_eq!(Path::new(&common), w.work.join(".git"), "a worktree of the asker's clone, not {}", old.display());
    let _ = std::fs::remove_dir_all(&w.tmp);
}

/// Arugula #1776: a chief of staff replaced by a new block of the same
/// session name asks, and its approved start launches its agent.
#[test]
fn a_start_asked_by_a_replacing_chief_of_staff_launches_its_agent() {
    let w = world("replaced-start", false);
    w.d.post(&format!("/api/panes/{}/close", w.chief), json!({}));
    w.d.wait_for("closed", || pane(&w.d, w.chief).is_none());
    let config = json!({ "agent": "acp", "command": [PYTHON, fake()], "cwd": w.work, "title": "Chief of staff",
        "prompt": "hello" });
    let chief = w.d.open_with(json!({ "type": "agent", "config": config }));
    w.d.wait(chief, "idle");
    assert_ne!(chief, w.chief, "a new block");
    let mcp = Mcp::bridge(&w.d, Some(chief));
    let asked = mcp
        .call("ask_approval", json!({ "action": "start", "issue": "#12", "why": "it's next", "project": "prj_1" }))
        .unwrap();
    assert_eq!(asked["ask"], "prp_0", "{asked}");
    let card = w.f.asked("POST /api/daemon/projects/prj_1/proposals")[0].clone();
    assert_eq!((&card["session"], &card["pane"]), (&json!("Chief of staff"), &json!(chief)), "{card}");
    w.f.send(json!({ "t": "op", "id": "s-replaced", "op": { "op": "agents.approved", "ask": "prp_0",
        "project": "prj_1", "action": "start", "session": card["session"], "pane": card["pane"],
        "issue": { "id": "iss_12", "number": 12, "title": "Fix the login" } } }));
    w.d.wait_for("its answer", || w.f.answer("s-replaced").is_some());
    let a = w.f.answer("s-replaced").unwrap();
    assert_eq!(a["answer"], "approved", "{a}");
    let block = a["block"].as_u64().unwrap();
    w.d.wait(block, "idle");
    assert!(prompts(&w.d, block).contains("Work on #12, \\\"Fix the login\\\"."), "{}", prompts(&w.d, block));
    let _ = std::fs::remove_dir_all(&w.tmp);
}

/// Arugula #1771: a chief of staff closes the agent its own approved card
/// started, with no card, and no other block; reads a pane in another tab,
/// read-only; each is a line in its staff room and its log, once a day for
/// a read; and its person's pause in Sharing stops all of it.
#[test]
fn a_chief_of_staff_closes_what_its_card_started_and_reads_any_pane_alone_until_paused() {
    let w = world("alone", true);
    let (d, f) = (&w.d, &w.f);
    let session = "Chief of staff · prj_1";
    let config = json!({ "agent": "acp", "command": [PYTHON, fake()], "cwd": w.work, "title": "Chief of staff",
        "session": session, "prompt": "hello" });
    let chief = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(chief, "idle");
    let as_chief = |tool: &str, args: Value| super::mcp::agent_mcp(d, chief, tool, args);
    let mut op = json!({ "op": "agents.approved", "ask": "prp_7", "project": "prj_1", "action": "task",
        "agent": "codex", "prompt": "Look it over", "session": session, "pane": chief });
    f.send(json!({ "t": "op", "id": "alone-1", "op": op.clone() }));
    d.wait_for("its answer", || f.answer("alone-1").is_some());
    let a = f.answer("alone-1").unwrap();
    assert_eq!(a["answer"], "approved", "{a}");
    let mine = a["block"].as_u64().unwrap();
    d.wait(mine, "idle");
    let started = &pane(d, mine).unwrap()["started_by"];
    assert_eq!(started["by"], "an approved card (prp_7)", "{started}");
    assert_eq!(started["session"], session, "{started}");
    assert!(started.get("block").is_none(), "the asker may close it, not type into it: {started}");
    let typed = as_chief("send_input", json!({ "pane": mine, "text": "hi" })).unwrap_err();
    assert!(typed.contains("another tab") || typed.contains("wasn't started by this agent"), "{typed}");

    // Another session's card, and the old world's chief: not this one's.
    op["ask"] = json!("prp_8");
    op["session"] = json!("Chief of staff");
    op["pane"] = json!(w.chief);
    f.send(json!({ "t": "op", "id": "alone-2", "op": op }));
    d.wait_for("its answer", || f.answer("alone-2").is_some());
    let theirs = f.answer("alone-2").unwrap()["block"].as_u64().unwrap();
    // Arugula #1881: refused for that, not for its tab.
    for other in [theirs, w.chief] {
        let e = as_chief("close", json!({ "pane": other })).unwrap_err();
        assert!(e.contains("isn't a block your own approved card started") && e.contains("ask_approval"), "{e}");
        assert!(pane(d, other).is_some());
    }
    // Nor may any other agent close the chief's card's block.
    let e = super::mcp::agent_mcp(d, w.chief, "close", json!({ "pane": mine })).unwrap_err();
    assert!(e.contains("another tab"), "{e}");

    // A pane in another tab, read twice: logged once. Its title @mentions
    // someone: in code in the line, so control takes it (Arugula #2091).
    let config = json!({ "agent": "acp", "command": [PYTHON, fake()], "cwd": w.work, "title": "Stuck @alecraso",
        "prompt": "hello" });
    let other = d.open_with(json!({ "type": "agent", "session": "elsewhere", "config": config }));
    d.wait(other, "idle");
    for _ in 0..2 {
        as_chief("read_output", json!({ "pane": other })).unwrap();
    }
    let e = super::mcp::agent_mcp(d, theirs, "read_output", json!({ "pane": other })).unwrap_err();
    assert!(e.contains("another tab"), "only a chief of staff reads alone: {e}");

    // Arugula #1853: a block its card's agent opened is the chief's to
    // close alone too, and no other agent's. Arugula #1881: a Doc, as the
    // live test's were, in the card's own tab, not the chief's.
    let sections = json!([{ "heading": "Findings", "intent": "what it found" }]);
    let shown = super::mcp::agent_mcp(d, mine, "doc", json!({ "kind": "new", "title": "Look", "sections": sections }));
    let shown = shown.unwrap()["block"].as_u64().unwrap();
    let tab = |id: u64| pane(d, id).unwrap()["tab"].clone();
    assert_eq!(tab(shown), tab(mine), "the Doc opens with its agent");
    assert_ne!(tab(mine), tab(chief), "a card's blocks open in a tab of their own");
    let e = super::mcp::agent_mcp(d, w.chief, "close", json!({ "pane": shown })).unwrap_err();
    assert!(e.contains("another tab"), "{e}");
    as_chief("close", json!({ "pane": shown })).unwrap();
    assert!(pane(d, shown).is_none() && pane(d, mine).is_some(), "the block alone");

    let closed = as_chief("close", json!({ "pane": mine })).unwrap();
    assert!(closed["summary"].as_str().unwrap().starts_with(&format!("Closed %{mine}")), "{closed}");
    assert!(pane(d, mine).is_none(), "closed");

    let posted = f.asked("POST /api/daemon/chat/rooms/dm_staff/messages");
    let lines: Vec<&str> = posted.iter().map(|b| b["text"].as_str().unwrap()).collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].starts_with(&format!("Done alone (1 of 50 today): read %{other}")), "{lines:?}");
    assert!(lines[0].contains("`Stuck @alecraso`"), "its title in code: {lines:?}");
    assert!(lines[1].starts_with(&format!("Done alone (2 of 50 today): closed %{shown} ")), "{lines:?}");
    assert!(lines[1].ends_with(&format!(", which %{mine}, an agent your card started, opened")), "{lines:?}");
    assert!(lines[2].starts_with(&format!("Done alone (3 of 50 today): closed %{mine} ")), "{lines:?}");
    assert!(lines[2].ends_with(", an agent your card started"), "{lines:?}");
    assert!(posted.iter().all(|b| b["session"] == session), "as the chief of staff's own session: {posted:?}");
    // Arugula #2091: each a log line, drawn as a system line, never unread.
    assert!(posted.iter().all(|b| b["line"] == true), "as log lines: {posted:?}");
    let log = std::fs::read_to_string(d.state.join("chief-alone.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 3, "{log}");

    // Its person pauses it: a read in another tab is refused again.
    let s = d.put("/api/sharing", json!({ "chief_alone": false }));
    assert_eq!(s["chief_alone"], false, "{s}");
    let e = as_chief("read_output", json!({ "pane": theirs })).unwrap_err();
    assert!(e.contains("your person paused what you do alone"), "{e}");
    d.put("/api/sharing", json!({ "chief_alone": true }));
    as_chief("read_output", json!({ "pane": theirs })).unwrap();
    let _ = std::fs::remove_dir_all(&w.tmp);
}

/// Arugula #2234: a chief of staff started from the Overview (a block it
/// didn't start) closes its own block, as its recipe says when it stands
/// down: not one of its Alone actions, so nothing is logged, even paused.
/// An agent that isn't a chief of staff still may not close its own.
#[test]
fn a_chief_of_staff_started_from_the_overview_closes_its_own_block() {
    let w = world("closeself", false);
    let d = &w.d;
    let e = super::mcp::agent_mcp(d, w.chief, "close", json!({ "pane": w.chief })).unwrap_err();
    assert!(e.contains("wasn't started by this agent"), "a title is no authority: {e}");
    assert!(pane(d, w.chief).is_some());

    let config = json!({ "agent": "acp", "command": [PYTHON, fake()], "cwd": w.work, "title": "Chief of staff",
        "session": "Chief of staff · prj_1", "prompt": "hello" });
    let chief = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(chief, "idle");
    assert!(pane(d, chief).unwrap()["started_by"]["block"].is_null(), "the Overview started it");
    d.put("/api/sharing", json!({ "chief_alone": false }));
    // Its own token, as its recipe's `close` goes: its answer goes with it.
    d.call(chief, "send", json!({ "text": format!("mcp close {}", json!({ "pane": chief })) }));
    d.wait_for("its block to close", || pane(d, chief).is_none());
    assert!(w.f.asked("POST /api/daemon/chat/rooms/dm_staff/messages").is_empty(), "nothing logged");
    assert!(!d.state.join("chief-alone.jsonl").exists(), "nothing logged");
    let _ = std::fs::remove_dir_all(&w.tmp);
}
