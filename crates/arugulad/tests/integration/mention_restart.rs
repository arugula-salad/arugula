//! Arugula #2022: a Claude Code session in a terminal keeps getting its
//! mentions across a daemon restart, and a mention says `delivered` only
//! when the session's hooks took it. Claude Code ends `arugula inbox` at
//! its hook's timeout, and an idle session has no other waiter until its
//! next turn: a mention for it then says `queued` and waits behind a card,
//! and the next waiter takes it. Against a fake control (as in
//! `mention_held`), a real daemon keeping its panes (`--keep-panes`), and a
//! fake `claude` that runs the real `arugula inbox` as Claude Code does.

#![cfg(unix)]

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use arugula_testkit::arugulad;
use serde_json::{Value, json};

use super::mention_agent_block::{Fake, answer, enroll, serve, states};

/// `seq` of room `ch_x`, from Ada, to the session called Worker.
fn mention(id: &str, seq: i64) -> String {
    json!({ "t": "op", "id": id, "op": { "op": "agents.mention", "room": "ch_x", "room_name": "general",
        "seq": seq, "author": "Ada", "text": format!("look at build {seq}"), "session": "worker" } })
    .to_string()
}

fn info(d: &arugula_testkit::Daemon, pane: u64) -> Value {
    d.get("/api/panes").as_array().unwrap().iter().find(|p| p["id"] == pane).cloned().unwrap_or_default()
}

fn cli_bin() -> PathBuf {
    let bin = Path::new(env!("CARGO_BIN_EXE_arugulad")).with_file_name("arugula");
    let status = Command::new(env!("CARGO")).args(["build", "-q", "-p", "arugula"]).status().unwrap();
    assert!(status.success(), "building the CLI");
    bin
}

/// A hook's input for session `sess-1`, as a file.
fn hook_input(root: &Path, event: &str) -> PathBuf {
    let path = root.join(format!("{event}.json"));
    let v = json!({ "session_id": "sess-1", "hook_event_name": event, "cwd": "/work",
                    "transcript_path": "/work/sess-1.jsonl" });
    std::fs::write(&path, v.to_string()).unwrap();
    path
}

/// A `claude` holding session `sess-1` that waits for follow-ups as Claude
/// Code does: `arugula inbox` in the background on `SessionStart`, and again
/// on each `Stop` (when the test touches `stop`). What a waiter is given
/// goes to `took`; the waiter's pid is in `waiter`.
fn fake_claude(root: &Path, cfg: &Path, cli: &Path) -> PathBuf {
    let script = root.join("claude");
    let (start, stop) = (hook_input(root, "SessionStart"), hook_input(root, "Stop"));
    std::fs::write(
        &script,
        format!(
            "#!/bin/bash\n\
             export CLAUDE_CODE_SESSION_ATTENDED=1\n\
             printf '{{\"pid\":%d,\"sessionId\":\"sess-1\",\"kind\":\"interactive\",\"entrypoint\":\"cli\",\"status\":\"idle\"}}' $$ > {cfg}/sessions/$$.json\n\
             wait_on() {{ ( exec {cli} inbox < \"$1\" 2>> {root}/took ) & echo $! > {root}/waiter; }}\n\
             wait_on {start}\n\
             while true; do\n\
               if [ -f {root}/stop ]; then rm {root}/stop; wait_on {stop}; fi\n\
               sleep 0.1\n\
             done\n",
            cfg = cfg.display(),
            cli = cli.display(),
            root = root.display(),
            start = start.display(),
            stop = stop.display(),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    script
}

fn took(root: &Path) -> String {
    std::fs::read_to_string(root.join("took")).unwrap_or_default()
}

fn waiter(root: &Path) -> i32 {
    std::fs::read_to_string(root.join("waiter")).unwrap().trim().parse().unwrap()
}

fn alive(pid: i32) -> bool {
    nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_ok()
}

/// The session's turn ends: Claude Code's `Stop` starts a new waiter,
/// which takes what's queued at once.
fn stop(d: &arugula_testkit::Daemon, root: &Path) {
    let before = waiter(root);
    std::fs::write(root.join("stop"), "").unwrap();
    d.wait_for("a new waiter", || waiter(root) != before);
}

/// [`stop`], with nothing queued: the new waiter waits.
fn stop_and_wait(d: &arugula_testkit::Daemon, root: &Path, pane: u64) {
    stop(d, root);
    d.wait_for("the new waiter waiting", || info(d, pane)["inbox"] == true);
}

/// Whether a mention's answer says it's queued (absent: it isn't).
fn queued(a: &Value) -> bool {
    a["routed"]["queued"] == true
}

#[test]
fn a_session_gets_its_mentions_across_a_restart_and_delivered_means_it_took_them() {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let f = Fake::default();
    let url = serve(&rt, f.clone());
    let cli = cli_bin();
    let root = std::env::temp_dir().join(format!("ilg-restart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cfg = root.join("cfg");
    std::fs::create_dir_all(cfg.join("sessions")).unwrap();
    // The conversation's title is the session's name (Worker).
    let project = cfg.join("projects/-work");
    std::fs::create_dir_all(&project).unwrap();
    let line = |v: Value| format!("{v}\n");
    std::fs::write(
        project.join("sess-1.jsonl"),
        line(json!({ "type": "user", "uuid": "u1", "parentUuid": null, "sessionId": "sess-1", "cwd": "/work",
                     "timestamp": "2026-12-07T20:00:00.000Z", "isSidechain": false,
                     "message": { "role": "user", "content": "hello" } }))
            + &line(json!({ "type": "ai-title", "aiTitle": "Worker", "sessionId": "sess-1" })),
    )
    .unwrap();
    let mut d = arugulad!("mentionrestart")
        .env("CLAUDE_CONFIG_DIR", &cfg)
        .env("ARUGULA_KEEP_GRACE_MS", "10000")
        .args(["--owner", "owner@example.com", "--tailscale-socket", "/nonexistent/sock", "--keep-panes"])
        .wait_secs(30)
        .start();
    d.stop();
    enroll(&d.state, &url);
    d.start();

    let claude = fake_claude(&root, &cfg, &cli);
    // Run from a shell, so it is the foreground process the daemon names.
    let pane = d.post("/api/run", json!({ "command": "exec bash --norc" }))["pane"].as_u64().unwrap();
    d.wait_for("the shell", || info(&d, pane)["running"] == true);
    std::thread::sleep(Duration::from_millis(500));
    d.post(&format!("/api/panes/{pane}/send"), json!({ "text": claude.display().to_string(), "enter": true }));
    d.wait_for("its SessionStart waiter", || info(&d, pane)["inbox"] == true);
    assert_eq!(info(&d, pane)["unhooked"], Value::Null, "its hooks were heard");
    d.wait_for("the daemon on the relay", || f.said.lock().unwrap().iter().any(|v| v["t"] == "ops"));

    // The waiter takes it: delivered, and its turn is working.
    f.outbox.lock().unwrap().push(mention("m1", 7));
    d.wait_for("the daemon's answer", || answer(&f, "m1").is_some());
    let a = answer(&f, "m1").unwrap();
    assert_eq!((a["routed"]["step"].as_str(), queued(&a)), (Some("named"), false), "{a}");
    d.wait_for("the waiter given it", || took(&root).contains("look at build 7"));
    d.wait_for("working", || states(&f).contains(&(7, "working".into())));
    stop_and_wait(&d, &root, pane);
    d.wait_for("read", || states(&f).contains(&(7, "read".into())));

    // The daemon restarts (an update) under the waiting session: the same
    // waiter waits on the next daemon, and takes the next mention.
    let pid = waiter(&root);
    let relayed = f.said.lock().unwrap().iter().filter(|v| v["t"] == "ops").count();
    d.stop();
    std::thread::sleep(Duration::from_millis(500));
    assert!(alive(pid), "the waiter outlived the daemon");
    d.start();
    assert_eq!(info(&d, pane)["running"], true, "the pane was kept");
    d.wait_for("the same waiter, back", || info(&d, pane)["inbox"] == true);
    assert_eq!(waiter(&root), pid, "no new waiter: the old one came back");
    d.wait_for("the daemon on the relay again", || {
        f.said.lock().unwrap().iter().filter(|v| v["t"] == "ops").count() > relayed
    });
    f.outbox.lock().unwrap().push(mention("m2", 8));
    d.wait_for("the daemon's answer", || answer(&f, "m2").is_some());
    assert!(!queued(&answer(&f, "m2").unwrap()), "delivered across the restart");
    d.wait_for("the waiter given it", || took(&root).contains("look at build 8"));
    d.wait_for("working", || states(&f).contains(&(8, "working".into())));
    stop_and_wait(&d, &root, pane);
    d.wait_for("read", || states(&f).contains(&(8, "read".into())));

    // Claude Code ends the waiter at its hook's timeout, and the session
    // is idle: nothing would take a mention. It says queued, not
    // delivered, waits behind a card, and nothing is typed or taken.
    nix::sys::signal::kill(nix::unistd::Pid::from_raw(waiter(&root)), nix::sys::signal::Signal::SIGTERM).unwrap();
    d.wait_for("no waiter", || info(&d, pane)["inbox"] != true);
    f.outbox.lock().unwrap().push(mention("m3", 9));
    d.wait_for("the daemon's answer", || answer(&f, "m3").is_some());
    let a = answer(&f, "m3").unwrap();
    assert!(queued(&a), "no one listens: {a}");
    let reason = || info(&d, pane)["reason"].clone();
    d.wait_for("the card", || reason()["kind"] == "input");
    assert_eq!(reason()["actions"], json!(["deliver", "dismiss"]), "{}", reason());
    let headline = reason()["headline"].as_str().unwrap_or_default().to_owned();
    assert!(headline.contains("(no listener on this session, idle for "), "it says why: {headline}");
    assert!(!took(&root).contains("look at build 9"), "{}", took(&root));
    assert!(!states(&f).iter().any(|(seq, _)| *seq == 9), "queued is not working: {:?}", states(&f));

    // Its next turn's waiter takes it, and the card goes.
    stop(&d, &root);
    d.wait_for("the new waiter given it", || took(&root).contains("look at build 9"));
    d.wait_for("working", || states(&f).contains(&(9, "working".into())));
    d.wait_for("the card gone", || reason().is_null());

    drop(d);
    let _ = std::fs::remove_dir_all(&root);
}
