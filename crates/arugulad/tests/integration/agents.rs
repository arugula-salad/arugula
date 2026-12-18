//! M6b: agent blocks, as ACP clients, against a scripted fake agent server
//! (`fake_acp.py`): turns, permissions (approve, deny, always, cancel),
//! cost, history, search, push, a reboot (the agent dies with the daemon
//! and the session comes back with `session/resume`), and, under a systemd
//! user manager, a restart with an approval pending that the agent server
//! lives through.
//!
//! Real adapters (Claude Code, Codex) are in `agents_real.rs`,
//! which costs money and only runs when asked to.

// Over the daemon's Unix socket; Windows gets its named pipe in M56 (#219).
#![cfg(unix)]

use crate::agentd;

use std::time::Duration;

use agentd::*;
use serde_json::{Value, json};
#[test]
fn an_agent_block_runs_turns_and_asks_before_it_acts() {
    let d = Daemon::child();
    let id = d.open("hello");
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.state(id);
    assert_eq!(s["status"], "ready");
    assert_eq!(s["server"]["name"], "fake-acp");
    assert!(entries(&s).iter().any(|e| e["type"] == "agent" && e["text"] == "Hello! I am fake."), "{s}");
    assert_eq!(s["cost"]["total"], 0.01);
    assert_eq!(s["cost"]["last_turn"], 0.01);
    let info = d.get(&format!("/api/blocks/{id}"))["info"].clone();
    assert_eq!(info["type"], "agent");

    // It asks before it runs something; approving runs it.
    d.call(id, "send", json!({ "text": "run touch x" }));
    assert_eq!(d.wait(id, "needs-input"), "needs_input");
    let s = d.state(id);
    let p = &s["pending"][0];
    assert_eq!(
        (p["title"].as_str(), p["tool"].as_str(), p["command"].as_str()),
        (Some("touch x"), Some("Bash"), Some("touch x"))
    );
    // The panes' summary follows the block's state a moment later.
    let mut summary = d.get("/api/panes");
    for _ in 0..50 {
        if summary.as_array().unwrap().iter().any(|p| p["id"] == id && p["attention"] == "needs_input") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        summary = d.get("/api/panes");
    }
    assert!(summary.as_array().unwrap().iter().any(|p| p["id"] == id && p["attention"] == "needs_input"), "{summary}");
    let (status, _) = d.raw(
        "POST",
        &format!("/api/blocks/{id}/call/approve"),
        Some(json!({ "id": p["id"], "option": "allow-with-updates" })),
    );
    assert_eq!(status, 400, "the agent's own allow_always is never picked");
    d.call(id, "approve", json!({ "id": p["id"] }));
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.state(id);
    let tool = last_tool(&s);
    assert_eq!((tool["status"].as_str(), tool["exit"].as_i64()), (Some("completed"), Some(0)), "{tool}");
    assert_eq!(tool["output"], "\u{1b}[32mran: touch x\u{1b}[0m\r\n", "command output, ANSI and all");
    assert!(s["pending"].as_array().unwrap().is_empty());
    assert!((s["cost"]["last_turn"].as_f64().unwrap() - 0.01).abs() < 1e-9, "per-turn delta of a cumulative cost");

    // Denying, with a reason.
    d.call(id, "send", json!({ "text": "run rm -rf y" }));
    d.wait(id, "needs-input");
    d.call(id, "deny", json!({ "reason": "not that" }));
    d.wait(id, "idle");
    let s = d.state(id);
    assert_eq!(last_tool(&s)["status"], "failed");
    assert!(entries(&s).iter().any(|e| e["text"] == "Denied rm -rf y: not that"), "{s}");

    // "Always": the block remembers it and answers next time itself.
    d.call(id, "send", json!({ "text": "run make" }));
    d.wait(id, "needs-input");
    d.call(id, "approve", json!({ "option": "always" }));
    d.wait(id, "idle");
    assert_eq!(d.state(id)["allow"], json!([{ "tool": "Bash", "title": "make" }]));
    d.call(id, "send", json!({ "text": "run make" }));
    assert_eq!(d.wait(id, "idle"), "done", "never asked");
    assert!(entries(&d.state(id)).iter().any(|e| e["text"] == "Allowed make (always allowed)"));
    d.wait_for("the rule saved in its config", || {
        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(d.state.join("layout.json")).unwrap()).unwrap();
        saved["panes"][id.to_string()]["config"]["allow"] == json!([{ "tool": "Bash", "title": "make" }])
    });

    // Cancel mid-turn, and with a request open (answered `cancelled`).
    d.call(id, "send", json!({ "text": "slow" }));
    d.wait_for("streaming", || {
        entries(&d.state(id)).iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains("tick 1")))
    });
    d.call(id, "cancel", json!({}));
    assert_eq!(d.wait(id, "idle"), "idle");
    assert_eq!(d.state(id)["last_stop"], "cancelled");
    d.call(id, "send", json!({ "text": "run sleep 100" }));
    d.wait(id, "needs-input");
    d.call(id, "cancel", json!({}));
    assert_eq!(d.wait(id, "idle"), "idle");
    let s = d.state(id);
    assert_eq!((s["last_stop"].as_str(), s["pending"].as_array().unwrap().len()), (Some("cancelled"), 0));

    // The transcript as Markdown; tail prints it too.
    let text = d.raw("GET", &format!("/api/panes/{id}/capture"), None).1;
    assert!(text.contains("## You\n\nrun touch x"), "{text}");
    assert!(text.contains("**Ran** `touch x` (completed, exit 0)\n\n```\nran: touch x\n```"), "{text}");
    assert_eq!(d.raw("GET", &format!("/api/panes/{id}/tail"), None).1, text);

    // History has its commands and turns; search finds what it said.
    let h = d.get(&format!("/api/history?pane={id}"));
    let texts: Vec<&str> = h.as_array().unwrap().iter().filter_map(|c| c["text"].as_str()).collect();
    assert!(texts.contains(&"touch x") && texts.iter().any(|t| t.ends_with(": hello")), "{h}");
    // A refused command never ran: no exit code, so it isn't a failure. A
    // turn isn't a command either.
    let denied = h.as_array().unwrap().iter().find(|c| c["text"] == "rm -rf y").unwrap();
    assert_eq!((denied["kind"].as_str(), denied["exit"].is_null()), (Some("command"), true), "{h}");
    let turn = h.as_array().unwrap().iter().find(|c| c["text"].as_str().is_some_and(|t| t.ends_with(": hello")));
    assert_eq!(turn.map(|t| t["kind"].clone()), Some(json!("agent")), "{h}");
    assert!(turn.unwrap()["exit"].is_null(), "{h}");
    let ran = h.as_array().unwrap().iter().find(|c| c["text"] == "touch x").unwrap();
    assert_eq!((ran["kind"].as_str(), ran["exit"].as_i64()), (Some("command"), Some(0)), "{h}");
    let failed = d.get(&format!("/api/history?pane={id}&failed=1"));
    assert!(failed.as_array().unwrap().is_empty(), "nothing ran and failed: {failed}");
    let hits = d.get("/api/search?re=Hello!%20I%20am");
    assert!(hits.as_array().unwrap().iter().any(|h| h["pane"] == id), "{hits}");

    // Closing it ends the agent server.
    let pid = d.state(id)["pid"].as_u64().unwrap();
    assert!(alive(pid));
    d.post(&format!("/api/panes/{id}/close"), json!({}));
    d.wait_for("the agent server to go", || !alive(pid));
}

#[test]
fn an_agents_tool_calls_are_not_failed_commands_in_history() {
    // A Read that failed is the agent's step, not a shell command with an
    // exit code.
    let d = Daemon::child();
    let id = d.open("read /nope/a.txt");
    assert_eq!(d.wait(id, "idle"), "done");
    let h = d.get(&format!("/api/history?pane={id}"));
    let read = h.as_array().unwrap().iter().find(|c| c["text"] == "Read /nope/a.txt").expect("it is in history");
    assert_eq!(read["kind"], "agent", "{h}");
    assert!(read["exit"].is_null(), "{h}");
    let failed = d.get(&format!("/api/history?pane={id}&failed=1"));
    assert!(failed.as_array().unwrap().is_empty(), "{failed}");
    let agent = d.get(&format!("/api/history?pane={id}&kind=agent"));
    assert!(agent.as_array().unwrap().iter().any(|c| c["text"] == "Read /nope/a.txt"), "{agent}");
    let commands = d.get(&format!("/api/history?pane={id}&kind=command"));
    assert!(commands.as_array().unwrap().is_empty(), "{commands}");
}

#[test]
fn a_block_starts_with_the_rules_and_mode_it_was_given() {
    // #163: a lead pre-authorizes its subagent's tools and mode.
    let d = Daemon::child();
    let config = json!({
        "agent": "acp", "command": ["python3", fake()], "cwd": d.sessions, "prompt": "mode",
        "allow": [{ "tool": "Bash" }], "permission_mode": "acceptEdits",
    });
    let id = d.open_with(json!({ "type": "agent", "config": config }));
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.state(id);
    assert!(entries(&s).iter().any(|e| e["text"] == "Mode: acceptEdits"), "{s}");
    assert_eq!((s["permission_mode"].as_str(), s["allow"].clone()), (Some("acceptEdits"), json!([{ "tool": "Bash" }])));
    d.call(id, "send", json!({ "text": "run cargo test" }));
    assert_eq!(d.wait(id, "idle"), "done", "never asked");
    assert!(entries(&d.state(id)).iter().any(|e| e["text"] == "Allowed cargo test (always allowed)"));

    // A mode the agent doesn't have is said, not swallowed.
    let config = json!({ "agent": "acp", "command": ["python3", fake()], "cwd": d.sessions, "prompt": "mode", "permission_mode": "yolo" });
    let id = d.open_with(json!({ "type": "agent", "config": config }));
    // #1584: a refused mode is a warning on the block, and its turn still
    // ends done, not needs_input.
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.state(id);
    assert!(entries(&s).iter().any(|e| e["text"] == "Couldn't switch to permission mode yolo: Invalid Mode"), "{s}");
    assert_eq!(s["permission_mode_warning"], "Couldn't switch to permission mode yolo: Invalid Mode");
    assert_eq!(s["error"], Value::Null, "{s}");
    assert!(entries(&s).iter().any(|e| e["text"] == "Mode: default"), "{s}");
}

#[test]
fn a_title_the_person_gave_outranks_the_session_s_and_can_be_cleared() {
    // #629: the adapter titles its session at any time; the person's name
    // for the block stays, and `set_title` changes or clears it.
    let d = Daemon::child();
    let config = json!({
        "agent": "acp", "command": ["python3", fake()], "cwd": d.sessions, "prompt": "hello", "title": "Review lane",
    });
    let id = d.open_with(json!({ "type": "agent", "config": config }));
    assert_eq!(d.wait(id, "idle"), "done");
    assert_eq!(d.state(id)["title"], "Review lane");

    // The adapter's update comes after: it doesn't replace it.
    d.call(id, "send", json!({ "text": "retitle Fix the parser" }));
    assert_eq!(d.wait(id, "idle"), "done");
    assert_eq!(d.state(id)["title"], "Review lane");
    let panes = d.get("/api/panes");
    let card = panes.as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone();
    assert_eq!(card["title"], "Review lane", "{card}");

    // Renamed, then cleared: the session's title is back.
    d.call(id, "set_title", json!({ "title": "Parser lane" }));
    assert_eq!(d.state(id)["title"], "Parser lane");
    d.call(id, "set_title", json!({ "title": "" }));
    assert_eq!(d.state(id)["title"], "Fix the parser");
    d.call(id, "set_title", json!({ "title": "Again" }));
    d.call(id, "set_title", json!({ "title": null }));
    assert_eq!(d.state(id)["title"], "Fix the parser");

    // It's in the config the block is saved with, so a restart keeps it.
    d.call(id, "set_title", json!({ "title": "Kept" }));
    d.wait_for("the title saved in its config", || {
        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(d.state.join("layout.json")).unwrap()).unwrap();
        saved["panes"][id.to_string()]["config"]["title"] == "Kept"
    });
}

#[test]
fn a_burst_of_chunks_is_sent_to_clients_once_per_tick() {
    // #713: each publish sends the block's whole state to every client, so a
    // stream of small chunks, with gaps (as Claude Code's), is drawn on the
    // 120 ms tick, not once per chunk.
    let d = Daemon::child();
    let id = d.open("hello");
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.fixture("agent_burst", "an agent streams 50 chunks, 10 ms apart");
    let mut ws = s.ws();
    ws.until("the block's state", |m| m["type"] == "block" && m["block"] == id);
    let started = std::time::Instant::now();
    d.call(id, "send", json!({ "text": "stream 50 10" }));
    let mut sent = 0;
    let end = loop {
        let m = ws.until("a block state", |m| m["type"] == "block" && m["block"] == id);
        sent += 1;
        if m["state"]["status"] == "ready"
            && entries(&m["state"]).iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains("w49")))
        {
            break started.elapsed();
        }
    };
    // Whatever is still on its way.
    while ws.recv(Duration::from_millis(300)).is_some() {
        sent += 1;
    }
    let ticks = end.as_millis() as usize / 120;
    eprintln!("{sent} block states in {end:?}");
    assert!(sent <= ticks + 4, "{sent} block states in {end:?} for 50 chunks");
}

#[test]
fn a_client_that_takes_patches_is_sent_what_changed() {
    // #713: a page that asks for patches gets an agent's new entries, not
    // its whole transcript again, and they add up to the block's state.
    let d = Daemon::child();
    let id = d.open("hello");
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.fixture("agent_patches", "a client that takes patches follows an agent streaming");
    let mut ws = s.ws();
    let hello = ws.until("hello", |m| m["type"] == "hello");
    let mut state = ws.until("the block's state", |m| m["type"] == "block" && m["block"] == id)["state"].clone();
    ws.send(json!({ "type": "block_patches" }));
    // A page is sent an agent's states while it shows it (#739).
    ws.send(view_of(&hello, id));
    d.call(id, "send", json!({ "text": "stream 20 10" }));
    let (mut patches, mut sent, mut whole) = (0, 0, 0);
    loop {
        let m = ws.until("a block state", |m| m["type"] == "block" && m["block"] == id);
        let next = m["state"].clone();
        if next.get("entries_at").is_some() {
            patches += 1;
            sent += next.to_string().len();
            whole += arugula_proto::block_patch::merge(&state, next.clone()).unwrap().to_string().len();
            assert!(entries(&next).len() <= 2, "a patch sends what changed: {next}");
        }
        state = arugula_proto::block_patch::merge(&state, next).expect("each patch follows the last");
        if state["status"] == "ready"
            && entries(&state).iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains("w19")))
        {
            break;
        }
    }
    eprintln!("{patches} patches: {sent} bytes, {whole} bytes whole");
    assert!(patches > 0, "no patches");
    assert_eq!(entries(&state), entries(&d.state(id)));
}

/// The `view` a page sends while it shows `pane`'s tab, from its `hello`.
fn view_of(hello: &Value, pane: u64) -> Value {
    let tabs = hello["state"]["tabs"].as_array().unwrap();
    let has = |t: &&Value| t["layout"]["panes"].as_array().unwrap().iter().any(|p| p[0] == pane);
    let tab = tabs.iter().find(has).map(|t| t["id"].clone()).unwrap();
    json!({ "type": "view", "tab": tab, "cols": 100, "rows": 30, "zoom": null, "claim": false })
}

#[test]
fn a_page_is_sent_an_agent_only_while_it_shows_it() {
    // #739: a page showing another tab isn't sent a streaming agent's
    // states. Shown it, it gets the block whole at once, then patches. A
    // client that doesn't take patches (the CLI's fronts) still gets every
    // state, shown or not.
    let d = Daemon::child();
    let id = d.open("hello");
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.fixture("agent_shown", "a page is sent an agent's states only while it shows its tab");
    let mut page = s.ws();
    let hello = page.until("hello", |m| m["type"] == "hello");
    let (agent_tab, other_tab) = (view_of(&hello, id), view_of(&hello, 1));
    assert_ne!(agent_tab["tab"], other_tab["tab"], "the agent opened a tab of its own");
    page.send(json!({ "type": "block_patches" }));
    page.send(other_tab);
    page.ping(1);
    let mut cli = s.ws();
    cli.until("hello", |m| m["type"] == "hello");
    cli.ping(1);

    d.call(id, "send", json!({ "text": "stream 10 20" }));
    assert_eq!(d.wait(id, "idle"), "done");
    let done = |m: &Value| entries(&m["state"]).iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains("w9")));
    let mut cli_states = 0;
    cli.until("the CLI is sent the finished turn", |m| {
        let is = m["type"] == "block" && m["block"] == id;
        cli_states += is as usize;
        is && done(m) && m["state"]["status"] == "ready"
    });
    assert!(cli_states > 1, "the CLI follows it: {cli_states} states");
    page.send(json!({ "type": "ping", "id": 2 }));
    let mut page_states = 0;
    page.until("pong", |m| {
        page_states += (m["type"] == "block" && m["block"] == id) as usize;
        m["type"] == "pong" && m["id"] == 2
    });
    assert_eq!(page_states, 0, "nothing of a block it doesn't show");

    // It shows it: the block whole, as it is now.
    page.send(agent_tab);
    let m = page.until("the block, shown", |m| m["type"] == "block" && m["block"] == id);
    assert!(m["state"].get("entries_at").is_none(), "whole, not a patch: {m}");
    assert_eq!(entries(&m["state"]), entries(&d.state(id)));
    // ...and what changes next as a patch on it.
    let mut state = m["state"].clone();
    d.call(id, "send", json!({ "text": "stream 3 20" }));
    loop {
        let m = page.until("a patch", |m| m["type"] == "block" && m["block"] == id);
        state = arugula_proto::block_patch::merge(&state, m["state"].clone()).expect("each patch follows the last");
        if state["status"] == "ready"
            && entries(&state).iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains("w2")))
        {
            break;
        }
    }
    assert_eq!(entries(&state), entries(&d.state(id)));
}

#[test]
fn standing_rules_outlive_the_block_that_made_them() {
    // #166: "Always" for a directory or everywhere is the daemon's, not the
    // block's: the next block checks it, it survives a restart, and
    // forgetting it takes effect at once.
    let mut d = Daemon::child();
    let here = d.sessions.join("repo");
    let below = here.join("crates");
    let elsewhere = d.sessions.with_extension("elsewhere");
    for dir in [&below, &elsewhere] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let open_in = |d: &Daemon, cwd: &std::path::Path, prompt: &str| {
        let config = json!({ "agent": "acp", "command": ["python3", fake()], "cwd": cwd, "prompt": prompt });
        d.open_with(json!({ "type": "agent", "config": config }))
    };
    let asked = |d: &Daemon, id: u64, text: &str| -> bool {
        d.call(id, "send", json!({ "text": text }));
        let asked = d.wait(id, "idle") == "needs_input";
        if asked {
            d.call(id, "deny", json!({}));
            d.wait(id, "idle");
        }
        asked
    };

    let a = open_in(&d, &here, "run make");
    d.wait(a, "needs-input");
    let (status, body) =
        d.raw("POST", &format!("/api/blocks/{a}/call/approve"), Some(json!({ "option": "once", "scope": "cwd" })));
    assert_eq!(status, 400, "a scope goes with always: {body}");
    d.call(a, "approve", json!({ "option": "always", "scope": "cwd" }));
    d.wait(a, "idle");
    let here_s = here.display().to_string();
    assert!(
        entries(&d.state(a))
            .iter()
            .any(|e| e["text"] == format!("Allowed make, and from now on: Bash (any) in {here_s}"))
    );
    assert_eq!(d.state(a)["allow"], json!([]), "not the block's own rule");
    let rules = d.get("/api/rules");
    assert_eq!(rules["rules"][0]["cwd"], json!(here_s), "{rules}");
    assert_eq!(rules["rules"][0]["text"], json!(format!("Bash (any) in {here_s}")));

    // A new block under that directory never asks; one elsewhere does.
    let b = open_in(&d, &below, "run cargo build");
    assert_eq!(d.wait(b, "idle"), "done", "never asked");
    assert!(
        entries(&d.state(b))
            .iter()
            .any(|e| e["text"] == format!("Allowed cargo build (standing rule: Bash (any) in {here_s})")),
        "{}",
        d.state(b)
    );
    let c = open_in(&d, &elsewhere, "hello");
    d.wait(c, "idle");
    assert!(asked(&d, c, "run make"));

    // Everywhere, for a prefix: that command and its arguments, nothing else.
    d.call(c, "send", json!({ "text": "run cargo test" }));
    d.wait(c, "needs-input");
    d.call(c, "approve", json!({ "option": "always", "scope": "everywhere", "prefix": "cargo test" }));
    d.wait(c, "idle");
    assert!(!asked(&d, c, "run cargo test --workspace"));
    assert!(asked(&d, c, "run cargo testify"));
    assert!(asked(&d, c, "run cargo test; rm -rf x"));
    assert_eq!(d.get("/api/rules")["rules"][1]["text"], "Bash cargo test… everywhere");

    // In the daemon's state, not a block's: they survive a restart.
    assert!(std::fs::read_to_string(d.state.join("rules.json")).unwrap().contains("cargo test"));
    d.stop();
    d.start();
    let e = open_in(&d, &elsewhere, "run cargo test -p x");
    assert_eq!(d.wait(e, "idle"), "done", "never asked after a restart");

    // Forgetting one: the next request asks again.
    d.raw("DELETE", "/api/rules/1", None);
    assert_eq!(d.get("/api/rules")["rules"].as_array().unwrap().len(), 1);
    assert!(asked(&d, e, "run cargo test -p y"));
    assert_eq!(d.raw("DELETE", "/api/rules/7", None).0, 404);
    d.raw("DELETE", "/api/rules", None);
    let f = open_in(&d, &below, "hello");
    d.wait(f, "idle");
    assert!(asked(&d, f, "run make"));
    let _ = std::fs::remove_dir_all(&elsewhere);
}

#[test]
fn after_a_reboot_the_transcript_is_back_and_the_session_resumes() {
    let mut d = Daemon::child();
    let id = d.open("remember kestrel");
    d.wait(id, "idle");
    let pid = d.state(id)["pid"].as_u64().unwrap();
    // Mid-turn, with an approval open: then the daemon (and, without
    // systemd, everything it started) goes away, as in a reboot.
    d.call(id, "send", json!({ "text": "run sleep 1" }));
    d.wait(id, "needs-input");
    d.stop();
    d.wait_for("the agent to die with it", || !alive(pid));

    d.start();
    d.wait_for("the block", || d.raw("GET", &format!("/api/blocks/{id}"), None).0 == 200);
    d.wait_for("the session", || d.state(id)["status"] == "ready");
    let s = d.state(id);
    assert_ne!(s["pid"].as_u64(), Some(pid), "a new agent server");
    assert!(s["pending"].as_array().unwrap().is_empty(), "its request died with it");
    let text = d.raw("GET", &format!("/api/panes/{id}/capture"), None).1;
    assert!(text.contains("remember kestrel") && text.contains("Started the agent again"), "{text}");
    assert_eq!(text.matches("## You\n\nremember kestrel").count(), 1, "resumed, not replayed: {text}");
    d.call(id, "send", json!({ "text": "recall" }));
    d.wait(id, "idle");
    assert!(entries(&d.state(id)).iter().any(|e| e["text"] == "You said kestrel."), "the agent's context came back");

    // With policy none it waits for "Resume". (Clients set policies over
    // the WebSocket; here, in the saved layout while the daemon is down.)
    d.stop();
    let path = d.state.join("layout.json");
    let mut saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    saved["panes"][id.to_string()]["policy"] = json!({ "kind": "none" });
    std::fs::write(&path, saved.to_string()).unwrap();
    d.start();
    d.wait_for("the block", || d.raw("GET", &format!("/api/blocks/{id}"), None).0 == 200);
    assert_eq!(d.state(id)["status"], "stopped");
    assert!(d.state(id)["pid"].is_null());
    d.call(id, "resume", json!({}));
    d.wait_for("the session", || d.state(id)["status"] == "ready");
    d.call(id, "send", json!({ "text": "recall" }));
    d.wait(id, "idle");
}

/// An agent that never answers `session/load` after a reboot: the block
/// gives up on it, says so and starts a new session; one that doesn't answer
/// `session/new` either stops the block, with its stderr
/// (https://app.arugula.io/issues/iss_dbc1393e26549eaa3413372b47da2b2d).
#[test]
fn an_agent_that_never_reopens_its_session_gets_a_new_one_or_stops() {
    let mut d = Daemon::child_env(&[], &[("ARUGULA_ACP_STARTUP_MS", "1500")]);
    let config =
        json!({ "agent": "acp", "command": [PYTHON, fake(), "--no-resume"], "cwd": d.sessions, "prompt": "hello" });
    let id = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(id, "idle");
    let first = d.state(id)["session_id"].clone();
    let reboot = |d: &mut Daemon| {
        let pid = d.state(id)["pid"].as_u64().unwrap();
        d.stop();
        d.wait_for("the agent to die with it", || !alive(pid));
        d.start();
        d.wait_for("the block", || d.raw("GET", &format!("/api/blocks/{id}"), None).0 == 200);
    };

    std::fs::write(d.sessions.join("unanswered"), "session/load\n").unwrap();
    reboot(&mut d);
    d.wait_for("a new session", || d.state(id)["status"] == "ready");
    let s = d.state(id);
    assert!(s["session_id"].is_string() && s["session_id"] != first, "{s}");
    let text = d.raw("GET", &format!("/api/panes/{id}/capture"), None).1;
    assert!(text.contains("Couldn't resume the earlier conversation; started a new one."), "{text}");
    d.call(id, "send", json!({ "text": "hello" }));
    assert_eq!(d.wait(id, "idle"), "done");

    std::fs::write(d.sessions.join("unanswered"), "session/load\nsession/new\n").unwrap();
    reboot(&mut d);
    d.wait_for("the block to stop", || d.state(id)["status"] == "exited");
    let error = d.state(id)["error"].as_str().unwrap_or_default().to_owned();
    assert!(error.contains("didn't answer session/new, and said nothing for 1.5 s"), "{error}");
    assert!(error.contains("not answering session/new"), "its stderr: {error}");
}

/// A `session/load` that replays a long conversation takes longer than the
/// bound, but the agent isn't silent while it does: the block waits for it
/// and resumes, rather than starting a new session.
#[test]
fn a_session_load_that_replays_for_a_while_is_waited_for() {
    let mut d = Daemon::child_env(&[], &[("ARUGULA_ACP_STARTUP_MS", "1000")]);
    let config = json!({ "agent": "acp", "command": [PYTHON, fake(), "--no-resume"], "cwd": d.sessions, "prompt": "remember kestrel" });
    let id = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(id, "idle");
    let first = d.state(id)["session_id"].clone();
    let pid = d.state(id)["pid"].as_u64().unwrap();
    // 15 updates 200 ms apart: 3 s of replay, under a 1 s bound of silence.
    std::fs::write(d.sessions.join("load-slowly"), "15 200").unwrap();
    d.stop();
    d.wait_for("the agent to die with it", || !alive(pid));
    d.start();
    d.wait_for("the block", || d.raw("GET", &format!("/api/blocks/{id}"), None).0 == 200);
    d.wait_for("the session", || d.state(id)["status"] == "ready");
    let s = d.state(id);
    assert_eq!(s["session_id"], first, "the same session: {s}");
    let text = d.raw("GET", &format!("/api/panes/{id}/capture"), None).1;
    assert!(!text.contains("Couldn't resume"), "{text}");
    d.call(id, "send", json!({ "text": "recall" }));
    d.wait(id, "idle");
    assert!(entries(&d.state(id)).iter().any(|e| e["text"] == "You said kestrel."), "the session came back");
}

const CUT_PROMPT: &str = "Arugula restarted while you were working and your last turn was cut off. Check what you had started (background shells may still be running), then carry on.";

/// #680: a turn the daemon's restart cut off comes back as a card with
/// Continue, which sends the agent on; nothing is sent without it.
#[test]
fn a_turn_cut_off_by_a_restart_asks_whether_to_continue() {
    let mut d = Daemon::child();
    let id = d.open("hello");
    d.wait(id, "idle");
    d.call(id, "send", json!({ "text": "slow" }));
    d.wait_for("the turn to run", || d.state(id)["status"] == "working");
    d.stop();
    d.start();
    d.wait_for("the block", || d.raw("GET", &format!("/api/blocks/{id}"), None).0 == 200);
    assert_eq!(d.wait(id, "needs-input"), "needs_input");
    let text = d.raw("GET", &format!("/api/panes/{id}/capture"), None).1;
    assert!(
        text.contains("Started the agent again") && text.contains("The daemon restarted during this turn"),
        "{text}"
    );
    let list = d.get("/api/attention");
    let card = list.as_array().unwrap().iter().find(|i| i["pane"] == id).unwrap_or_else(|| panic!("{list}"));
    assert_eq!(card["reason"]["actions"], json!(["continue", "dismiss"]), "{card}");
    assert!(card["reason"]["headline"].as_str().unwrap().contains("cut"), "{card}");
    assert!(!text.contains(CUT_PROMPT), "nothing is sent on its own: {text}");

    d.post("/api/attention/act", json!({ "action": "continue", "pane": id }));
    d.wait_for("the prompt to be sent", || {
        entries(&d.state(id)).iter().any(|e| e["type"] == "user" && e["text"] == CUT_PROMPT)
    });
    d.wait(id, "idle");
    // The attention list catches up with the block a moment later, under
    // load: wait for the card to go rather than read it once.
    d.wait_for("the card to go", || {
        let list = d.get("/api/attention");
        list.as_array().unwrap().iter().all(|i| i["pane"] != id || i["state"] != "needs_input")
    });
}

/// #617: the card a restart leaves isn't a question: a prompt (MCP's
/// prompt_agent, `arugula send --wait`) goes, as Continue or typing in the
/// block would, and clears it.
#[test]
fn a_prompt_reaches_an_agent_whose_turn_a_restart_cut_off() {
    let mut d = Daemon::child();
    let id = d.open("hello");
    d.wait(id, "idle");
    d.call(id, "send", json!({ "text": "slow" }));
    d.wait_for("the turn to run", || d.state(id)["status"] == "working");
    d.stop();
    d.start();
    d.wait_for("the block", || d.raw("GET", &format!("/api/blocks/{id}"), None).0 == 200);
    assert_eq!(d.wait(id, "needs-input"), "needs_input");
    let v = d.post(&format!("/api/panes/{id}/prompt"), json!({ "text": "hello" }));
    assert_eq!(v["result"], "done", "{v}");
    let s = d.state(id);
    assert!(entries(&s).iter().any(|e| e["type"] == "user" && e["text"] == "hello"), "{s}");
    assert!(!entries(&s).iter().any(|e| e["text"] == CUT_PROMPT), "{s}");
    d.wait_for("the card to go", || {
        let list = d.get("/api/attention");
        list.as_array().unwrap().iter().all(|i| i["pane"] != id || i["state"] != "needs_input")
    });
}

/// #680: only a real interruption is a card: a block that was idle comes
/// back idle.
#[test]
fn an_idle_agent_comes_back_idle_after_a_restart() {
    let mut d = Daemon::child();
    let id = d.open("hello");
    d.wait(id, "idle");
    d.stop();
    d.start();
    d.wait_for("the block", || d.raw("GET", &format!("/api/blocks/{id}"), None).0 == 200);
    d.wait_for("the session", || d.state(id)["status"] == "ready");
    let text = d.raw("GET", &format!("/api/panes/{id}/capture"), None).1;
    assert!(text.contains("Started the agent again") && !text.contains("The daemon restarted"), "{text}");
    let list = d.get("/api/attention");
    assert!(list.as_array().unwrap().iter().all(|i| i["pane"] != id || i["state"] != "needs_input"), "no card: {list}");
}

/// #680: `arugula wait` rides out a daemon restart and returns what the
/// daemon answers after it; a timeout ends it even if the daemon never
/// comes back.
#[test]
fn wait_reconnects_when_the_daemon_restarts() {
    // Built before the turn starts: a cold build outlasts it.
    let cli = cli_bin();
    let mut d = Daemon::child();
    let id = d.open("hello");
    d.wait(id, "idle");
    d.call(id, "send", json!({ "text": "slow" }));
    d.wait_for("the turn to run", || d.state(id)["status"] == "working");
    let sock = d.sock();
    let wait = |args: &[&str]| {
        let mut c = std::process::Command::new(&cli);
        c.arg("--socket").arg(&sock).args(["wait", &format!("%{id}")]).args(args);
        c.env_remove("ARUGULA_PANE").stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        c
    };
    let child = wait(&["--needs-input", "--timeout", "60"]).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(700));
    d.stop();
    std::thread::sleep(Duration::from_millis(700));
    d.start();
    let out = child.wait_with_output().unwrap();
    let (so, se) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{so}{se}");
    assert_eq!(so.trim(), "needs-input", "the real result, from the new daemon");
    assert_eq!(se.matches("the daemon went away; waiting for it").count(), 1, "said once: {se}");

    // Gone for good: it gives up at its own timeout, as a timeout.
    d.stop();
    let out = wait(&["--idle", "--timeout", "1"]).output().unwrap();
    assert_eq!(out.status.code(), Some(124), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stderr).contains("timed out"));
}

#[test]
fn a_turn_whose_prompt_is_held_for_background_work_is_not_working() {
    // #681: claude-agent-acp delivers a turn's result, then holds the answer
    // to `session/prompt` while background subagents live. The block says
    // it's idle, but `wait --idle` waits for the real end (#606), and a
    // cancel gets on to what's queued rather than dropping it.
    let d = Daemon::child();
    let id = open_claude(&d, "held");
    d.wait_for("the turn to be held", || d.state(id)["held"] == true);
    let s = d.state(id);
    assert_eq!(s["attention"], "idle", "{s}");
    assert_eq!(s["status"], "working", "the prompt is still open: {s}");
    assert!(entries(&s).iter().any(|e| e["type"] == "agent" && e["text"] == "All done; the report is above."), "{s}");
    let v = d.get(&format!("/api/panes/{id}/wait?until=idle&timeout=1"));
    assert_eq!(v["result"], "timeout", "{v}");
    d.call(id, "send", json!({ "text": "hello" }));
    d.call(id, "cancel", json!({}));
    d.wait_for("the queued prompt to go", || {
        entries(&d.state(id)).iter().any(|e| e["type"] == "agent" && e["text"] == "Hello! I am fake.")
    });
    assert_eq!(d.wait(id, "idle"), "done");
}

#[test]
fn send_now_stops_the_turn_and_its_queued_message_goes_next() {
    // Arugula #2279: Send now, on a message queued behind a working turn,
    // as Esc then the message in Claude Code. The running turn is
    // cancelled, that message goes next, and the others still go, in order,
    // after it.
    let d = Daemon::child();
    let id = d.open("slow");
    d.wait_for("streaming", || {
        entries(&d.state(id)).iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains("tick 1")))
    });
    d.call(id, "send", json!({ "text": "remember queued" }));
    d.call(id, "send", json!({ "text": "hello" }));
    let queue = d.state(id)["queue"].clone();
    assert_eq!(queue[1]["text"], "hello", "{queue}");
    // The owner's own: no one else's name on it, and no mention.
    assert_eq!((queue[1]["by"].clone(), queue[1]["mention"].clone()), (json!(null), json!(false)), "{queue}");
    let v = d.call(id, "interrupt", json!({ "id": queue[1]["id"] }));
    assert_eq!(v["interrupted"], true, "{v}");
    d.wait_for("both prompts to have run", || d.state(id)["turns"] == 3 && d.state(id)["status"] == "ready");
    let s = d.state(id);
    let all = entries(&s);
    let said: Vec<&str> = all.iter().filter(|e| e["type"] == "user").filter_map(|e| e["text"].as_str()).collect();
    assert_eq!(said, ["slow", "hello", "remember queued"], "{s}");
    let stops: Vec<(&str, &str)> = s["recent_turns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["prompt"].as_str().unwrap_or(""), t["stop"].as_str().unwrap_or("")))
        .collect();
    assert_eq!(stops, [("remember queued", "end_turn"), ("hello", "end_turn"), ("slow", "cancelled")], "{s}");
    assert!(all.iter().any(|e| e["text"] == "Interrupted to send a queued message now"), "{s}");

    // A message that isn't queued any more is refused, and nothing stops.
    let (status, body) =
        d.raw("POST", &format!("/api/blocks/{id}/call/interrupt"), Some(json!({ "id": queue[1]["id"] })));
    assert_eq!(status, 400, "{body}");
    assert!(body.contains("isn't queued any more"), "{body}");
}

/// Arugula #2279: Send now is its sender's alone. A teammate sees the
/// owner's queued message as someone else's and may not send it now, nor
/// may the owner send a teammate's; each may their own. Who sent it is the
/// daemon's word, whatever the request says.
#[test]
fn only_its_sender_may_send_a_queued_message_now() {
    const FRIEND: &str = "friend@example.com";
    let d = Daemon::child_with(&["--owner", "me@example.com", "--tailscale-socket", "/nonexistent/sock"]);
    let id = d.open("hello");
    d.wait(id, "idle");
    let panes = d.get("/api/panes");
    let session = panes.as_array().unwrap().iter().find(|p| p["id"] == id).unwrap()["session"].as_u64().unwrap();
    d.post("/api/acl", json!({ "session": session, "principal": format!("tailnet:{FRIEND}"), "role": "editor" }));
    d.trust(id, &format!("tailnet:{FRIEND}"), 30);
    let friend = |m: &str, args: Value| d.raw_as(FRIEND, "POST", &format!("/api/blocks/{id}/call/{m}"), Some(args));
    d.call(id, "send", json!({ "text": "slow" }));
    d.wait_for("streaming", || {
        entries(&d.state(id)).iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains("tick 1")))
    });
    // The owner's, claiming to be the friend's; then the friend's.
    d.call(id, "send", json!({ "text": "remember mine", "by_who": format!("tailnet:{FRIEND}") }));
    // Once the trust has reached the block.
    d.wait_for("the friend's send", || friend("send", json!({ "text": "hello" })).0 == 200);
    let queue = d.state(id)["queue"].clone();
    let who: Vec<&str> = queue.as_array().unwrap().iter().filter_map(|q| q["who"].as_str()).collect();
    assert_eq!(who, ["owner", &format!("tailnet:{FRIEND}")], "{queue}");
    let (mine, theirs) = (queue[0]["id"].clone(), queue[1]["id"].clone());

    let (status, body) = friend("interrupt", json!({ "id": mine }));
    assert_eq!(status, 400, "the friend can't send the owner's now: {body}");
    assert!(body.contains("only whoever sent it"), "{body}");
    let (status, body) = d.raw("POST", &format!("/api/blocks/{id}/call/interrupt"), Some(json!({ "id": theirs })));
    assert_eq!(status, 400, "nor the owner the friend's: {body}");
    assert_eq!(d.state(id)["status"], "working", "nothing was stopped");

    let (status, body) = friend("interrupt", json!({ "id": theirs }));
    assert_eq!(status, 200, "{body}");
    d.wait_for("both prompts", || d.state(id)["turns"] == 4 && d.state(id)["status"] == "ready");
    let all = entries(&d.state(id));
    let said: Vec<&str> = all.iter().filter(|e| e["type"] == "user").filter_map(|e| e["text"].as_str()).collect();
    assert_eq!(said, ["hello", "slow", "hello", "remember mine"]);
}

#[test]
fn wait_idle_waits_for_what_an_agent_left_running() {
    // #606: a Claude Code agent that ended its turn with a shell command
    // running in the background carries on when it ends; `wait --idle`
    // waits for that. #700: the turn it wakes for counts as one.
    let d = Daemon::child();
    let id = open_claude(&d, "bg 5");
    d.wait_for("its turn to end with a task in the background", || {
        let s = d.state(id);
        s["attention"] == "done" && s["background"].as_array().is_some_and(|b| b.len() == 1)
    });
    assert_eq!(d.wait(id, "idle"), "done");
    assert_eq!(d.state(id)["background"], json!([]), "the wait lasted until the task ended");
    d.wait_for("the turn it woke for", || d.state(id)["turns"] == 2);
    let s = d.state(id);
    assert_eq!(s["background"], json!([]), "{s}");
    assert!(entries(&s).iter().any(|e| e["text"] == "The background task finished."), "{s}");
    assert_eq!(s["recent_turns"][0]["prompt"], "(woken by a background task)", "{s}");
}

/// A claude-agent-acp block whose first prompt is `prompt`.
fn open_claude(d: &Daemon, prompt: &str) -> u64 {
    let name = "FAKE_ACP_NAME=@agentclientprotocol/claude-agent-acp";
    let config =
        json!({ "agent": "acp", "command": ["env", name, "python3", fake()], "cwd": d.sessions, "prompt": prompt });
    d.open_with(json!({ "type": "agent", "config": config }))
}

/// Whether the block is between turns (ready), has heard from its woken
/// cycle, and yet shows working. The woken text matters: the pane's attention
/// follows at the next publish tick (#713), so just after a turn ends a block
/// is ready while its pane still shows that turn working.
fn woken(d: &Daemon, id: u64) -> bool {
    let s = d.state(id);
    let panes = d.get("/api/panes");
    s["status"] == "ready"
        && entries(&s).iter().any(|e| e["text"] == "The background task finished.")
        && panes.as_array().unwrap().iter().any(|p| p["id"] == id && p["attention"] == "working")
}

#[test]
fn an_agent_woken_by_a_background_task_shows_working_then_done() {
    // #681: after the turn, claude-agent-acp runs a cycle of its own, outside
    // any prompt, and closes it with an autonomous-origin usage_update.
    let d = Daemon::child();
    let id = open_claude(&d, "wake");
    d.wait_for("the woken agent to show working", || woken(&d, id));
    assert_eq!(d.wait(id, "idle"), "done");
    // The pane shows it at the next publish tick (#713).
    d.wait_for("the pane to stop showing working", || !woken(&d, id));
    let s = d.state(id);
    assert!(entries(&s).iter().any(|e| e["text"] == "The background task finished."), "{s}");
}

#[test]
fn a_woken_agent_that_never_closes_goes_back_to_idle() {
    let d = Daemon::child_env(&[], &[("ARUGULA_AUTONOMOUS_QUIET_MS", "1500")]);
    let id = open_claude(&d, "wake-open");
    d.wait_for("the woken agent to show working", || woken(&d, id));
    assert_eq!(d.wait(id, "idle"), "done");
    // The pane shows it at the next publish tick (#713).
    d.wait_for("the pane to stop showing working", || !woken(&d, id));
}

/// #716: a prompt that comes while the agent works on a cycle it woke for
/// waits for that cycle, then goes as a turn of its own. claude-agent-acp
/// folds one sent during the cycle into it and never answers it, which
/// left the block working on it for good, with everything queued behind it.
#[test]
fn a_prompt_during_a_woken_cycle_goes_when_the_cycle_ends() {
    let d = Daemon::child();
    let id = open_claude(&d, "wake");
    d.wait_for("the woken agent to show working", || woken(&d, id));
    let sent = d.call(id, "send", json!({ "text": "hello" }));
    assert_eq!(sent["queued"], 1, "held while the cycle runs: {sent}");
    d.wait_for("the held prompt's turn", || {
        entries(&d.state(id)).iter().any(|e| e["type"] == "agent" && e["text"] == "Hello! I am fake.")
    });
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.state(id);
    assert_eq!(s["queued"], json!([]), "{s}");
    let folded = entries(&s).iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains("Folded in")));
    assert!(!folded, "sent into the cycle: {s}");
    assert_eq!(s["recent_turns"][0]["prompt"], "hello", "{s}");
}

/// #1455: after shells in the background (two started, one stopped, the
/// other's output read), claude-agent-acp took the turn's result for a task
/// notification's and never answered the prompt: the block showed working
/// for good, with prompts queued behind it. prompt_agent now says its
/// prompt is queued and when the turn last showed anything; the turn, quiet
/// after that result, is let go, ends done, and the prompt goes.
#[test]
fn a_turn_ended_as_a_task_notification_goes_idle_and_takes_the_next_prompt() {
    let d = Daemon::child_env(&[], &[("ARUGULA_AUTONOMOUS_QUIET_MS", "4000")]);
    // It builds the CLI: before the turn, whose quiet is short.
    let mcp = Mcp::bridge(&d, None);
    let id = open_claude(&d, "notified");
    d.wait_for("the turn's report", || {
        let s = d.state(id);
        s["status"] == "working"
            && entries(&s).iter().any(|e| e["text"] == "Both checks are done; the report is above.")
    });
    let v = mcp.call("prompt_agent", json!({ "pane": id, "text": "hello", "timeout": 1 })).unwrap();
    let summary = v["summary"].as_str().unwrap_or_default();
    assert!(
        summary.contains("your prompt is queued")
            && summary.contains("its turn has run")
            && summary.contains("its last output was"),
        "{v}"
    );
    d.wait_for("the queued prompt's turn", || {
        entries(&d.state(id)).iter().any(|e| e["type"] == "agent" && e["text"] == "Hello! I am fake.")
    });
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.state(id);
    assert_eq!(s["queued"], json!([]), "{s}");
    assert_eq!(s["recent_turns"][0]["prompt"], "hello", "{s}");
    assert_eq!(s["recent_turns"][1]["prompt"], "notified", "{s}");
    assert_eq!(s["recent_turns"][1]["stop"], "end_turn", "let go, not stopped: {s}");
}

/// ...but not a turn that is busy and quiet: the same result while a tool
/// call of the turn runs (a long build that prints nothing) for longer than
/// the quiet period. It ends as it always did.
#[test]
fn a_task_notification_during_a_quiet_tool_call_leaves_the_turn_alone() {
    let d = Daemon::child_env(&[], &[("ARUGULA_AUTONOMOUS_QUIET_MS", "2000")]);
    let id = open_claude(&d, "notified-busy");
    d.wait_for("the build's end", || entries(&d.state(id)).iter().any(|e| e["text"] == "The tests passed."));
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.state(id);
    assert_eq!(s["recent_turns"][0]["stop"], "end_turn", "{s}");
    let let_go = entries(&s).iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains("Arugula closed it")));
    assert!(!let_go, "let go mid-build: {s}");
}

/// ...and one that never closes holds it only until its quiet period ends.
#[test]
fn a_prompt_during_a_woken_cycle_that_never_closes_goes_after_the_quiet() {
    let d = Daemon::child_env(&[], &[("ARUGULA_AUTONOMOUS_QUIET_MS", "1500")]);
    let id = open_claude(&d, "wake-open");
    d.wait_for("the woken agent to show working", || woken(&d, id));
    d.call(id, "send", json!({ "text": "hello" }));
    d.wait_for("the turn to finish", || {
        d.state(id)["status"] == "ready" && entries(&d.state(id)).iter().any(|e| e["text"] == "Hello! I am fake.")
    });
    // The pane shows it at the next publish tick (#713).
    d.wait_for("the pane to stop showing working", || !woken(&d, id));
    assert_eq!(d.wait(id, "idle"), "done");
}

#[test]
fn an_agent_that_dies_says_so_and_starts_again_on_send() {
    let d = Daemon::child();
    let id = d.open("crash");
    assert_eq!(d.wait(id, "idle"), "needs_input");
    let s = d.state(id);
    assert_eq!(s["status"], "exited");
    assert!(s["error"].as_str().unwrap().contains("exited with code 3"), "{s}");
    d.call(id, "send", json!({ "text": "hello" }));
    assert_eq!(d.wait(id, "idle"), "done");
    assert_eq!(d.state(id)["status"], "ready");
    // Bad configs are refused up front.
    let (status, err) =
        d.raw("POST", "/api/blocks", Some(json!({ "type": "agent", "config": { "agent": "fountain" } })));
    assert_eq!(status, 400, "{err}");
    let (status, err) =
        d.raw("POST", "/api/blocks", Some(json!({ "type": "agent", "vm": true, "config": { "agent": "claude" } })));
    assert_eq!(status, 400);
    // Its flag is off, or (without Labs) VMs aren't built.
    assert!(err.contains("sandbox providers") || err.contains("VMs aren't in this build"), "{err}");
}

/// Arugula #2289: Restart stops an agent block's server whatever it's doing
/// (here, mid-turn, as a stuck one would be) and starts it again in the same
/// block on the same conversation, with its mode and rules; what was queued
/// is sent once it's back. One that died restarts the same way.
#[test]
fn restart_brings_an_agent_back_on_the_same_conversation() {
    let d = Daemon::child();
    let config = json!({
        "agent": "acp", "command": ["python3", fake()], "cwd": d.sessions, "prompt": "remember kestrel",
        "allow": [{ "tool": "Bash" }], "permission_mode": "acceptEdits",
    });
    let id = d.open_with(json!({ "type": "agent", "config": config }));
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.state(id);
    let (session, pid) = (s["session_id"].clone(), s["pid"].as_u64().unwrap());
    assert!(session.is_string(), "{s}");

    d.call(id, "send", json!({ "text": "slow" }));
    d.wait_for("the turn to run", || d.state(id)["status"] == "working");
    d.call(id, "send", json!({ "text": "recall" }));
    assert_eq!(d.state(id)["queued"], json!(["recall"]));
    d.call(id, "restart", json!({}));
    d.wait_for("the old server to go", || !alive(pid));
    // The queued prompt goes once the conversation is open again: the
    // agent remembers what was said before the restart.
    d.wait_for("the queued prompt's answer", || entries(&d.state(id)).iter().any(|e| e["text"] == "You said kestrel."));
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.state(id);
    assert_eq!(s["session_id"], session, "the same conversation: {s}");
    assert_ne!(s["pid"].as_u64(), Some(pid), "a new agent server");
    assert_eq!((s["permission_mode"].as_str(), s["allow"].clone()), (Some("acceptEdits"), json!([{ "tool": "Bash" }])));
    let text = d.raw("GET", &format!("/api/panes/{id}/capture"), None).1;
    assert!(text.contains("Restarted the agent, cutting its turn off"), "{text}");
    assert!(!text.contains("Started the agent again") && !text.contains("The daemon restarted"), "{text}");
    assert_eq!(text.matches("## You\n\nremember kestrel").count(), 1, "resumed, not replayed: {text}");
    d.call(id, "send", json!({ "text": "mode" }));
    assert_eq!(d.wait(id, "idle"), "done");
    assert!(entries(&d.state(id)).iter().any(|e| e["text"] == "Mode: acceptEdits"), "its mode came back");
    // Nothing left for a person: no card asking to continue.
    d.wait_for("no card", || {
        let list = d.get("/api/attention");
        list.as_array().unwrap().iter().all(|i| i["pane"] != id || i["state"] != "needs_input")
    });

    // One that died (exited) comes back the same way.
    d.call(id, "send", json!({ "text": "crash" }));
    assert_eq!(d.wait(id, "idle"), "needs_input");
    assert_eq!(d.state(id)["status"], "exited");
    d.call(id, "restart", json!({}));
    d.wait_for("the session", || d.state(id)["status"] == "ready");
    let s = d.state(id);
    assert_eq!((s["session_id"].clone(), s["error"].clone()), (session, Value::Null), "{s}");
    d.call(id, "send", json!({ "text": "recall" }));
    assert_eq!(d.wait(id, "idle"), "done");
    let said = entries(&d.state(id)).iter().filter(|e| e["text"] == "You said kestrel.").count();
    assert_eq!(said, 2, "the agent's context came back again");
}

/// The CLI, built for its `arugula agent`.
fn cli_bin() -> std::path::PathBuf {
    arugula_testkit::arugula_cli!().to_path_buf()
}

/// #629: `arugula agent --title` names the block.
#[test]
fn the_cli_names_the_block_it_starts() {
    let d = Daemon::child();
    let cmd = format!("python3 {}", fake());
    let mut c = arugula_testkit::command(cli_bin());
    c.arg("--socket").arg(d.sock()).args(["agent", "--acp", &cmd, "--title", "Parser lane", "--cwd"]).arg(&d.sessions);
    c.arg("hello").env_remove("ARUGULA_PANE");
    let out = c.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let id = String::from_utf8_lossy(&out.stdout).trim().trim_start_matches('%').parse::<u64>().unwrap();
    d.wait(id, "idle");
    assert_eq!(d.state(id)["title"], "Parser lane");
}

/// What the fake adapter said `env NAME` was, on its last turn.
fn env_said(d: &Daemon, id: u64) -> String {
    entries(&d.state(id))
        .iter()
        .rev()
        .find_map(|e| e["text"].as_str().and_then(|t| t.strip_prefix("ENV ")).map(str::to_owned))
        .unwrap_or_else(|| panic!("no ENV line: {}", d.state(id)))
}

/// #379: a block's adapter logs in as whoever started it: the CLI's
/// `CLAUDE_CONFIG_DIR`, a pane's, an agent's (its `start_agent`), kept
/// across a restart; and a failed login says which one, and how to log in.
#[test]
fn a_block_uses_the_login_of_whoever_started_it() {
    let mut d = Daemon::child();
    let theirs = d.sessions.join("their-claude");
    let cmd = format!("python3 {}", fake());
    let cli = |dir: Option<&std::path::Path>| {
        let mut c = arugula_testkit::command(cli_bin());
        c.arg("--socket").arg(d.sock()).args(["agent", "--acp", &cmd, "--cwd"]).arg(&d.sessions);
        c.args(["env", "CLAUDE_CONFIG_DIR"]).env_remove("ARUGULA_PANE").env_remove("CLAUDE_CONFIG_DIR");
        if let Some(dir) = dir {
            c.env("CLAUDE_CONFIG_DIR", dir);
        }
        let out = c.output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().trim_start_matches('%').parse::<u64>().unwrap()
    };

    // `arugula agent` from a shell with its own login, and from one without.
    let a = cli(Some(&theirs));
    d.wait(a, "idle");
    assert_eq!(env_said(&d, a), format!("CLAUDE_CONFIG_DIR={}", theirs.display()));
    let plain = cli(None);
    d.wait(plain, "idle");
    assert_eq!(env_said(&d, plain), "CLAUDE_CONFIG_DIR unset", "the daemon's default");

    // *Start an agent…* beside a pane running `CLAUDE_CONFIG_DIR=… claude`
    // (a program the shell started with it; the shell has none). Linux
    // only: macOS shows no other process's environment.
    let sessions = d.sessions.clone();
    let claude =
        |prompt: &str| json!({ "agent": "claude", "command": ["python3", fake()], "cwd": sessions, "prompt": prompt });
    if cfg!(target_os = "linux") {
        let pane_dir = d.sessions.join("pane-claude");
        let pane = d.post("/api/run", json!({}))["pane"].as_u64().unwrap();
        let marker = "61.379";
        d.post(
            &format!("/api/panes/{pane}/send"),
            json!({ "text": format!("CLAUDE_CONFIG_DIR={} sleep {marker}", pane_dir.display()), "enter": true }),
        );
        d.wait_for("the pane's program", || {
            let ps = std::process::Command::new("ps").args(["-A", "-o", "args="]).output().unwrap();
            String::from_utf8_lossy(&ps.stdout).lines().any(|l| l.trim() == format!("sleep {marker}"))
        });
        let req =
            json!({ "type": "agent", "config": claude("env CLAUDE_CONFIG_DIR"), "split": pane, "from_pane": pane });
        let b = d.open_with(req);
        d.wait(b, "idle");
        assert_eq!(env_said(&d, b), format!("CLAUDE_CONFIG_DIR={}", pane_dir.display()));
    }

    // An agent that starts another hands it its login (start_agent beside it).
    let mut cfg = claude("env CLAUDE_CONFIG_DIR");
    cfg["claude_config_dir"] = json!(theirs);
    let lead = d.open_with(json!({ "type": "agent", "config": cfg }));
    d.wait(lead, "idle");
    assert_eq!(env_said(&d, lead), format!("CLAUDE_CONFIG_DIR={}", theirs.display()));
    let args = json!({ "agent": "claude", "command": cmd, "prompt": "env CLAUDE_CONFIG_DIR" });
    d.call(lead, "send", json!({ "text": format!("mcp start_agent {args}") }));
    d.wait(lead, "idle");
    let said = entries(&d.state(lead))
        .iter()
        .rev()
        .find_map(|e| e["text"].as_str().and_then(|t| t.strip_prefix("MCP ")).map(str::to_owned))
        .unwrap();
    let r: Value = serde_json::from_str(&said).unwrap();
    let started = r["structuredContent"]["block"].as_u64().unwrap_or_else(|| panic!("{r}"));
    d.wait(started, "idle");
    assert_eq!(env_said(&d, started), format!("CLAUDE_CONFIG_DIR={}", theirs.display()));

    // A restarted daemon starts it with the same login.
    d.stop();
    d.start();
    d.wait_for("the block", || d.raw("GET", &format!("/api/blocks/{a}"), None).0 == 200);
    d.wait_for("the session", || d.state(a)["status"] == "ready");
    d.call(a, "send", json!({ "text": "env CLAUDE_CONFIG_DIR" }));
    d.wait(a, "idle");
    assert_eq!(env_said(&d, a), format!("CLAUDE_CONFIG_DIR={}", theirs.display()));
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(d.state.join("layout.json")).unwrap()).unwrap();
    assert_eq!(saved["panes"][a.to_string()]["config"]["claude_config_dir"], json!(theirs), "kept, as a path");
    assert!(saved["panes"][plain.to_string()]["config"].get("claude_config_dir").is_none(), "{saved}");

    // A failed login says whose, and how to log in to it.
    let mut cfg = claude("expired");
    cfg["claude_config_dir"] = json!(theirs);
    let e = d.open_with(json!({ "type": "agent", "config": cfg }));
    d.wait(e, "idle");
    let s = d.state(e);
    let note = entries(&s)
        .iter()
        .rev()
        .find_map(|e| e["text"].as_str().filter(|t| t.starts_with("The turn failed")).map(str::to_owned))
        .unwrap();
    let dir = theirs.display();
    assert!(note.starts_with("The turn failed: Authentication required. "), "{note}");
    assert!(note.contains(&format!("It used the login in CLAUDE_CONFIG_DIR={dir}")), "{note}");
    assert!(note.contains(&format!("`CLAUDE_CONFIG_DIR={dir} claude`, then /login")), "{note}");
    assert!(s["error"].as_str().unwrap().contains(&format!("CLAUDE_CONFIG_DIR={dir}")), "the card's error too: {s}");
    let e = d.open_with(json!({ "type": "agent", "config": claude("expired") }));
    d.wait(e, "idle");
    let text = d.raw("GET", &format!("/api/panes/{e}/capture"), None).1;
    assert!(text.contains("It used Claude Code's default login"), "{text}");
    assert!(text.contains("run `claude`, then /login"), "{text}");
    // Another agent's failure is left as it was.
    let other = d.open_with(json!({ "type": "agent", "config": { "agent": "acp", "command": ["python3", fake()], "cwd": d.sessions, "prompt": "expired" } }));
    d.wait(other, "idle");
    assert_eq!(d.state(other)["error"], "Authentication required");
}

/// Under systemd: a restart with an approval pending. The agent server
/// lives through it (its scope; its pipes in the FD store), and the
/// approval, answered to the new daemon, still works.
#[test]
fn a_restart_mid_turn_keeps_the_agent_and_its_pending_approval() {
    let Some(d) = Daemon::service() else { return };
    let id = d.open("hello");
    d.wait(id, "idle");
    let pid = d.state(id)["pid"].as_u64().unwrap();
    d.call(id, "send", json!({ "text": "run make deploy" }));
    d.wait(id, "needs-input");
    let before = d.state(id)["pending"][0].clone();

    d.restart_service();
    d.wait_for("the block", || d.raw("GET", &format!("/api/blocks/{id}"), None).0 == 200);
    let s = d.state(id);
    assert_eq!(s["pid"].as_u64(), Some(pid), "the same agent server");
    assert_eq!(s["status"], "working", "the turn is still running");
    assert_eq!(s["pending"][0]["id"], before["id"], "the same request");
    assert_eq!(d.wait(id, "needs-input"), "needs_input");

    d.call(id, "approve", json!({ "id": before["id"] }));
    assert_eq!(d.wait(id, "idle"), "done", "the turn from before the restart ended");
    let s = d.state(id);
    assert_eq!(last_tool(&s)["output"], "\u{1b}[32mran: make deploy\u{1b}[0m\r\n");
    assert!(entries(&s).iter().any(|e| e["text"] == "Ran it."));
    // And it carries on.
    d.call(id, "send", json!({ "text": "hello" }));
    d.wait(id, "idle");
    assert_eq!(d.state(id)["turns"], 3);
    assert!(alive(pid));

    // A crash too.
    if let Some(unit) = d.unit() {
        assert!(systemctl(&["kill", "--kill-whom=main", "--signal=SIGKILL", unit]));
        std::thread::sleep(Duration::from_millis(300));
        d.wait_up();
    }
    d.wait_for("the block", || d.raw("GET", &format!("/api/blocks/{id}"), None).0 == 200);
    assert_eq!(d.state(id)["pid"].as_u64(), Some(pid));
    d.call(id, "send", json!({ "text": "recall" }));
    assert_eq!(d.wait(id, "idle"), "done");
    d.post(&format!("/api/panes/{id}/close"), json!({}));
    d.wait_for("the agent server to go", || !alive(pid));
}

/// M71: an image pasted into an agent block's composer reaches an agent
/// that takes images as an image content block, and one that doesn't as
/// its path; either way the transcript names it and the block serves it,
/// and the log keeps its name, not its data. Another file goes as its
/// path; only the block's own uploads are taken; and a paste into the
/// block (`arugula upload`) sends them.
#[test]
fn an_image_reaches_the_agent_as_an_image_or_a_path() {
    let tmp = std::env::temp_dir().join(format!("ilg-agent-images-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let d = Daemon::child_env(&[], &[("TMPDIR", tmp.to_str().unwrap())]);
    let open = |args: &[&str]| {
        let mut command = vec!["python3".to_owned(), fake()];
        command.extend(args.iter().map(|a| a.to_string()));
        let config = json!({ "agent": "acp", "command": command, "cwd": d.sessions, "prompt": "hello" });
        let id = d.open_with(json!({ "type": "agent", "config": config }));
        d.wait(id, "idle");
        id
    };
    let said =
        |id: u64| entries(&d.state(id)).iter().rev().find(|e| e["type"] == "agent").map(|e| e["text"].clone()).unwrap();
    let last_user = |id: u64| entries(&d.state(id)).into_iter().rev().find(|e| e["type"] == "user").unwrap();

    // An agent that takes images gets one.
    let a = open(&["--images"]);
    let up = d.upload(a, "png", &png());
    d.call(a, "send", json!({ "text": "look", "files": [up] }));
    assert_eq!(d.wait(a, "idle"), "done");
    assert_eq!(said(a), "Saw 1 image(s) ['image/png']; text []");
    let user = last_user(a);
    assert_eq!(user["text"], "look");
    let name = user["images"][0].as_str().unwrap().to_owned();
    assert!(name.ends_with(".png"), "{user}");
    let session = d.state(a)["session_id"].as_str().unwrap().to_owned();
    let sent: Value =
        serde_json::from_slice(&std::fs::read(d.sessions.join(format!("prompt-{session}.json"))).unwrap()).unwrap();
    assert_eq!(sent[1]["data"], PNG_B64, "{sent}");
    assert_eq!(sent[1]["_meta"]["arugula/image"], name);
    let served = d.call(a, "image", json!({ "name": name }));
    assert_eq!((served["mime"].as_str(), served["data"].as_str()), (Some("image/png"), Some(PNG_B64)));
    assert!(!std::path::Path::new(&up).exists(), "the upload went into the block");
    let log = std::fs::read_dir(d.state.join(format!("blocks/{a}")))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("seg-"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect::<String>();
    assert!(log.contains(&name) && !log.contains(PNG_B64), "the log names it");
    assert_eq!(d.raw("POST", &format!("/api/blocks/{a}/call/image"), Some(json!({ "name": "../kind" }))).0, 400);

    // Another file goes as its path; a file that isn't its upload, not at all.
    let notes = d.upload(a, "txt", b"some notes");
    d.call(a, "send", json!({ "text": "look", "files": [notes] }));
    d.wait(a, "idle");
    assert_eq!(last_user(a)["text"], format!("look\n\n{notes}"));
    let (status, body) =
        d.raw("POST", &format!("/api/blocks/{a}/call/send"), Some(json!({ "text": "x", "files": ["/etc/hosts"] })));
    assert_eq!(status, 400, "{body}");

    // One that takes none gets its path, to the copy the block keeps.
    let b = open(&[]);
    let up = d.upload(b, "png", &png());
    d.call(b, "send", json!({ "text": "look", "files": [up] }));
    d.wait(b, "idle");
    let user = last_user(b);
    let kept = d.state.join(format!("blocks/{b}/images/{}", user["images"][0].as_str().unwrap()));
    assert_eq!(said(b), format!("Saw 0 image(s) []; text ['{}']", kept.display()));
    assert_eq!(std::fs::read(&kept).unwrap(), png());

    // A paste into the block sends what it's given.
    let up = d.upload(b, "png", &png());
    let r = d.post(&format!("/api/panes/{b}/paste"), json!({ "paths": [up] }));
    assert_eq!(r, json!({ "pasted": true, "sent": true }));
    d.wait(b, "idle");
    let user = last_user(b);
    assert_eq!((user["text"].as_str(), user["images"].as_array().map(Vec::len)), (Some(""), Some(1)), "{user}");
    let _ = std::fs::remove_dir_all(&tmp);
}

/// #590: an agent started from a workspace member, any ACP agent and not
/// only Claude, is told on each prompt the trailers its turn's commits end
/// with: its session's `Chant-Agent` and the turn's `Chant-Run`, the run
/// the block records in chant's ledger. The transcript shows only what the
/// person said.
#[test]
fn a_member_s_agent_is_told_its_turn_s_run_trailer() {
    use std::os::unix::fs::PermissionsExt;
    let d = Daemon::child();
    // A stand-in chant: each ledger write's arguments and fields, a line.
    let chant = d.sessions.join("chant");
    let calls = d.sessions.join("chant.calls");
    std::fs::write(
        &chant,
        format!(
            "#!/bin/sh\n{{ printf '%s ' \"$@\"; cat; echo; }} >> '{}'\nprintf '{{\"run\":{{\"id\":\"x\"}}}}'\n",
            calls.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&chant, std::fs::Permissions::from_mode(0o755)).unwrap();
    let config = json!({
        "agent": "acp", "command": ["python3", fake()], "cwd": d.sessions, "prompt": "hello",
        "chant": { "root": d.sessions, "member": "app", "agent": "app", "chant": chant },
    });
    let id = d.open_with(json!({ "type": "agent", "config": config }));
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.state(id);
    let run = s["recent_turns"][0]["run"].as_str().unwrap().to_owned();
    assert!(run.starts_with(&format!("arugula-{id}-")), "{s}");
    let session = s["session_id"].as_str().unwrap();
    let sent: Value =
        serde_json::from_slice(&std::fs::read(d.sessions.join(format!("prompt-{session}.json"))).unwrap()).unwrap();
    assert_eq!(sent[0]["text"], "hello", "{sent}");
    assert_eq!(sent[1]["_meta"]["arugula/chantRun"], run.as_str(), "{sent}");
    let note = sent[1]["text"].as_str().unwrap();
    assert!(note.ends_with(&format!("\n\nChant-Agent: app\nChant-Run: {run}")), "{note}");
    let user = entries(&s).into_iter().find(|e| e["type"] == "user").unwrap();
    assert_eq!(user["text"], "hello", "the trailers are for the agent");

    // The ledger's start and end are that run.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let ledger = loop {
        let l = std::fs::read_to_string(&calls).unwrap_or_default();
        if l.contains(&format!("workspace runs end {run} --from -")) || std::time::Instant::now() > deadline {
            break l;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let start = ledger.lines().find(|l| l.starts_with("workspace runs start --from -")).expect(&ledger);
    assert!(start.contains(&format!("\"id\":\"{run}\"")), "{ledger}");
    assert!(ledger.contains(&format!("workspace runs end {run} --from -")), "{ledger}");

    // The next turn is another run, named on its own prompt.
    d.call(id, "send", json!({ "text": "again" }));
    assert_eq!(d.wait(id, "idle"), "done");
    let next = d.state(id)["recent_turns"][0]["run"].as_str().unwrap().to_owned();
    assert_ne!(next, run);
    let sent: Value =
        serde_json::from_slice(&std::fs::read(d.sessions.join(format!("prompt-{session}.json"))).unwrap()).unwrap();
    assert_eq!(sent[1]["_meta"]["arugula/chantRun"], next.as_str(), "{sent}");

    // A slash command goes alone, as typed (`/usage` runs only as a prompt
    // of one block; anything after `/compact` is its arguments).
    d.call(id, "send", json!({ "text": "/usage" }));
    assert_eq!(d.wait(id, "idle"), "done");
    let sent: Value =
        serde_json::from_slice(&std::fs::read(d.sessions.join(format!("prompt-{session}.json"))).unwrap()).unwrap();
    assert_eq!(sent, json!([{ "type": "text", "text": "/usage" }]));
}

/// A permission request reaches a subscribed phone as a push with what to
/// approve, and approving by its id (as the notification's action does)
/// works.
#[test]
fn a_permission_request_is_pushed_with_its_approval() {
    let d = Daemon::child();
    let phone = Phone::subscribe(&d);
    let id = d.open("run git push");
    let msg = phone.needs_you();
    assert_eq!(msg["pane"], id);
    assert_eq!(msg["body"], "wants to run git push");
    assert_eq!(msg["approve"]["title"], "git push");
    d.call(id, "approve", json!({ "id": msg["approve"]["id"] }));
    d.wait(id, "idle");
    assert_eq!(last_tool(&d.state(id))["status"], "completed");
}

/// An agent block whose command doesn't exist fails with the reason, and
/// the daemon goes on answering (it ended: SIGPIPE writing to it, #947).
#[test]
fn a_missing_command_fails_its_block_and_nothing_else() {
    let d = Daemon::child();
    let started = std::time::Instant::now();
    let (code, body) = d.raw(
        "POST",
        "/api/blocks",
        Some(json!({ "type": "agent", "config": { "agent": "acp", "command": ["/nonexistent/fountain", "acp"] } })),
    );
    assert!(started.elapsed() < Duration::from_secs(10), "it took {:?}", started.elapsed());
    assert_eq!(code, 200, "{body}");
    let b = serde_json::from_str::<Value>(&body).unwrap()["block"].as_u64().unwrap();
    d.wait_for("the reason", || d.state(b)["status"] == "exited");
    let st = d.state(b);
    assert!(st["error"].as_str().unwrap_or_default().contains("/nonexistent/fountain"), "{st}");
    // The daemon still answers, and another block still runs.
    assert_eq!(d.raw("GET", "/api/panes", None).0, 200);
    let ok = d.open("hello");
    assert_eq!(d.wait(ok, "idle"), "done");
}

#[test]
fn legacy_cloud_transcript_restores_without_launching_or_accepting_commands() {
    let mut d = Daemon::child();
    let (status, body) = d.raw(
        "POST",
        "/api/blocks",
        Some(json!({"type":"agent","config":{"agent":"fountain","fountain_agent":"legacy-agent"}})),
    );
    assert_eq!(status, 400);
    assert!(body.contains("retired"));
    let id = d.open("hello");
    d.wait(id, "idle");
    let transcript = entries(&d.state(id));
    d.stop();
    let path = d.state.join("layout.json");
    let mut saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let config = &mut saved["panes"][id.to_string()]["config"];
    config["agent"] = json!("fountain");
    config["fountain_agent"] = json!("legacy-agent");
    // Even an old explicit command override must not bypass retirement.
    config["command"] = json!(["python3", fake()]);
    std::fs::write(&path, saved.to_string()).unwrap();
    d.start();
    d.wait_for("legacy transcript", || d.raw("GET", &format!("/api/blocks/{id}"), None).0 == 200);
    let state = d.state(id);
    assert_eq!(state["status"], "stopped");
    assert_eq!(entries(&state), transcript);
    assert!(state["error"].as_str().unwrap().contains("retired"));
    for method in ["start", "send", "interrupt", "approve", "answer", "cancel", "resume"] {
        let (status, body) = d.raw("POST", &format!("/api/blocks/{id}/call/{method}"), Some(json!({"text":"hello"})));
        assert_eq!(status, 400, "{body}");
        assert!(body.contains("retired"), "{body}");
    }
    // A name an agent block doesn't declare never reaches it (#1796).
    for method in ["wake", "terminate", "pause"] {
        let (status, body) = d.raw("POST", &format!("/api/blocks/{id}/call/{method}"), Some(json!({"text":"hello"})));
        assert_eq!(status, 400, "{body}");
        assert!(body.contains("agent blocks have no method") && body.contains(method), "{body}");
    }
}

/// #372: the panes' summary says which issue an agent block was started on,
/// and its boards when they come after the start, so the sidebar and the
/// swarm show the chip without opening the block.
#[test]
fn an_agent_block_on_an_issue_says_so_in_the_panes_summary() {
    let d = Daemon::child();
    let plain = d.open("hello");
    let config = json!({ "agent": "acp", "command": ["python3", fake()], "cwd": d.sessions, "prompt": "hello", "work": { "issue": "#12" } });
    let id = d.open_with(json!({ "type": "agent", "config": config }));
    let on_issue = |pane: u64| {
        d.get("/api/panes").as_array().unwrap().iter().find(|p| p["id"] == pane).map(|p| p["on_issue"].clone())
    };
    assert_eq!(on_issue(id), Some(json!({ "issue": "#12" })));
    assert_eq!(on_issue(plain), Some(Value::Null), "an agent on no issue says nothing");

    let boards = json!([{ "project": "prj_1", "board": "brd_1", "title": "Launch", "row": "row_1" }]);
    d.call(id, "set_work", json!({ "boards": boards }));
    let mut now = on_issue(id);
    for _ in 0..50 {
        if now.as_ref().is_some_and(|v| v["boards"] == boards) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        now = on_issue(id);
    }
    assert_eq!(now, Some(json!({ "issue": "#12", "boards": boards })));
}

/// #930: `wait --idle` on a block mid-turn blocks until the turn ends, on
/// its first turn and on a later one (the one before ended `end_turn`).
#[test]
fn wait_idle_blocks_while_a_turn_is_running() {
    let d = Daemon::child();
    let working = |id: u64| {
        let v = d.get(&format!("/api/panes/{id}/wait?until=idle&timeout=1.5"));
        let s = d.state(id);
        assert_eq!(v["result"], "timeout", "wait --idle returned {v} mid-turn: {s}");
        assert_eq!(s["attention"], "working", "{s}");
    };
    // The first turn, as the block starts.
    let id = d.open("slow");
    working(id);
    d.call(id, "cancel", json!({}));
    assert_eq!(d.wait(id, "idle"), "idle");
    // ...and as claude-agent-acp, which has paths of its own.
    let c = open_claude(&d, "slow");
    working(c);
    d.call(c, "cancel", json!({}));
    assert_eq!(d.wait(c, "idle"), "idle");
    // A later turn, after one that ended `end_turn`.
    d.call(id, "send", json!({ "text": "hello" }));
    assert_eq!(d.wait(id, "idle"), "done");
    d.call(id, "send", json!({ "text": "slow" }));
    d.wait_for("streaming", || {
        entries(&d.state(id)).iter().any(|e| e["text"].as_str().is_some_and(|t| t.contains("tick 1")))
    });
    working(id);
    d.call(id, "cancel", json!({}));
    assert_eq!(d.wait(id, "idle"), "idle");
}

/// #1796: `start`, `resume`, `fork` and `restart` (Arugula #2289) start an agent block's process, as
/// `continue` does, so an editor the owner hasn't trusted to drive is
/// refused them; trusted, nothing refuses them for trust (whatever the
/// block then says); and the owner is never asked.
#[test]
fn starting_an_agent_block_needs_the_owners_trust() {
    const FRIEND: &str = "friend@example.com";
    let d = Daemon::child_with(&["--owner", "me@example.com", "--tailscale-socket", "/nonexistent/sock"]);
    let id = d.open("hello");
    d.wait(id, "idle");
    let panes = d.get("/api/panes");
    let session = panes.as_array().unwrap().iter().find(|p| p["id"] == id).unwrap()["session"].as_u64().unwrap();
    d.post("/api/acl", json!({ "session": session, "principal": format!("tailnet:{FRIEND}"), "role": "editor" }));
    let call = |m: &str| d.raw_as(FRIEND, "POST", &format!("/api/blocks/{id}/call/{m}"), Some(json!({})));
    let refused = |(status, why): &(u16, String)| *status == 403 && why.contains("ask them to trust you");
    for m in ["start", "resume", "fork", "restart"] {
        let got = call(m);
        assert!(refused(&got), "untrusted: {m}: {got:?}");
    }
    d.trust(id, &format!("tailnet:{FRIEND}"), 30);
    d.wait_for("the trust", || !refused(&call("fork")));
    for m in ["start", "resume", "fork", "restart"] {
        let got = call(m);
        assert!(!refused(&got), "trusted: {m}: {got:?}");
    }
    for m in ["start", "resume", "fork", "restart"] {
        let (status, why) = d.raw("POST", &format!("/api/blocks/{id}/call/{m}"), Some(json!({})));
        assert_ne!(status, 403, "owner: {m}: {why}");
    }
}
