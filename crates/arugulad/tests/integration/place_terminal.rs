//! Arugula #1596, `show` kind `place` with `pane: terminal`: the ref must be
//! a shell on this machine (a Changes block, an agent block or a pane that
//! isn't there is refused, saying what it is), a prompt's must be an agent,
//! and with no ref it opens a new shell for the person, in a session of their
//! own and not the agent's tab, and places that. Against a fake control
//! (which takes the pane and says where it put it) and a real daemon with
//! real panes.
#![cfg(unix)]

use std::{
    path::Path,
    process::Command,
    sync::{Arc, Mutex},
};

use serde_json::{Value, json};

use crate::agentd::{Daemon, Mcp, PYTHON, fake};

/// A fake control: the routes a joined daemon asks, and the layout changes
/// it is told (the bodies of `POST /api/daemon/layouts/{place}`, in order).
fn serve(told: Arc<Mutex<Vec<Value>>>) -> (tokio::runtime::Runtime, String) {
    use axum::{
        Json, Router,
        routing::{get, post},
    };
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .route(
            "/api/daemon/layouts/{place}",
            post(move |Json(b): Json<Value>| async move {
                told.lock().unwrap().push(b);
                Json(json!({
                    "layout": { "place": "board:brd_1", "rev": 1, "tabs": [] },
                    "pane": "pan_1", "tab": "tab_1",
                }))
            }),
        );
    let l = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    rt.spawn(async move { axum::serve(l, app).await.unwrap() });
    (rt, url)
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.com", "-c", "user.name=t", "-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(ok.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&ok.stderr));
}

fn place(mcp: &Mcp, pane: &str, target: Option<&str>) -> Result<Value, String> {
    let mut a = json!({ "kind": "place", "place": "board:brd_1", "pane": pane, "title": "For you" });
    if let Some(t) = target {
        a["ref"] = json!(t);
    }
    mcp.call("show", a)
}

fn tab_of(d: &Daemon, pane: u64) -> u64 {
    let panes = d.get("/api/panes");
    panes.as_array().unwrap().iter().find(|p| p["id"] == pane).unwrap_or_else(|| panic!("no %{pane}: {panes}"))["tab"]
        .as_u64()
        .unwrap()
}

#[test]
fn a_placed_terminal_must_be_a_shell_and_no_ref_opens_a_new_one() {
    let told = Arc::new(Mutex::new(Vec::new()));
    let (_rt, url) = serve(told.clone());
    let d = Daemon::child_in(&[], &[], move |state| {
        let keys = arugula_e2e::DeviceKeys::load_or_create(&state.join("daemon.key")).unwrap();
        let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
        let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
        std::fs::write(state.join("control.json"), saved.to_string()).unwrap();
    });

    // The real panes: a shell, a Changes block and the agent.
    let shell = d.post("/api/run", json!({}))["pane"].as_u64().unwrap();
    let repo = d.sessions.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
    let changes = d.open_with(json!({ "type": "diff", "config": { "repo": repo } }));
    let config = json!({ "agent": "acp", "command": [PYTHON, fake()], "cwd": d.sessions, "prompt": "hello" });
    let agent = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(agent, "idle");
    let mcp = Mcp::bridge(&d, Some(agent));
    let shown = |n: usize| assert_eq!(told.lock().unwrap().len(), n, "{:?}", told.lock().unwrap());

    // A shell passes, and control is told it.
    place(&mcp, "terminal", Some(&format!("%{shell}"))).unwrap();
    shown(1);
    assert_eq!(told.lock().unwrap()[0]["pane"]["ref"], format!("%{shell}"));

    // A Changes block is refused, saying what it is; control hears nothing.
    let e = place(&mcp, "terminal", Some(&format!("%{changes}"))).unwrap_err();
    assert!(e.contains(&format!("%{changes} is a Changes block, not a terminal")), "{e}");
    // The agent block, shown as a terminal, is refused; as a prompt it passes.
    let e = place(&mcp, "terminal", Some(&format!("%{agent}"))).unwrap_err();
    assert!(e.contains("an agent block, not a terminal: show it as prompt"), "{e}");
    place(&mcp, "prompt", Some(&format!("%{agent}"))).unwrap();
    shown(2);
    // And a shell isn't a prompt.
    let e = place(&mcp, "prompt", Some(&format!("%{shell}"))).unwrap_err();
    assert!(e.contains("is a shell, not a prompt"), "{e}");
    // A pane that isn't there.
    let e = place(&mcp, "terminal", Some("%9999")).unwrap_err();
    assert!(e.contains("no pane %9999 on"), "{e}");
    shown(2);

    // No ref: a new shell, not in the agent's tab, which control is told.
    let got = place(&mcp, "terminal", None).unwrap();
    shown(3);
    let new = told.lock().unwrap()[2]["pane"]["ref"].as_str().unwrap().to_owned();
    assert_eq!(got["terminal"], new.as_str(), "{got}");
    let id: u64 = new.trim_start_matches('%').parse().unwrap();
    assert_ne!(id, shell);
    assert_ne!(tab_of(&d, id), tab_of(&d, agent), "the person's shell is not the agent's tab");
    // The agent may type into it: it started it.
    mcp.call("send_input", json!({ "pane": new, "text": "echo hi" })).unwrap();

    for p in [id, shell, changes, agent] {
        d.post(&format!("/api/panes/{p}/close"), json!({}));
    }
}
