//! Arugula #2392: an agent block's MCP servers that need a sign-in.
//!
//! Against the fake ACP server (`fake_acp.py`), which plays Claude Code's
//! `system/init` (forwarded by claude-agent-acp as `_claude/sdkMessage`)
//! and claude-agent-acp's MCP OAuth link for a server a session is opened
//! with: the block says which servers need a sign-in, Sign in waits for the
//! turn, reopens the session with the server from Claude Code's settings,
//! and the server's link comes as the block's ask; opened, it signs in.

// Over the daemon's Unix socket.
#![cfg(unix)]

use crate::agentd;

use agentd::*;
use serde_json::{Value, json};

fn auth(s: &Value) -> Vec<Value> {
    s["mcp_auth"]["servers"].as_array().cloned().unwrap_or_default()
}

fn server<'a>(list: &'a [Value], name: &str) -> &'a Value {
    list.iter().find(|s| s["name"] == name).unwrap_or_else(|| panic!("no {name} in {list:?}"))
}

fn notes(s: &Value) -> Vec<String> {
    entries(s).iter().filter(|e| e["type"] == "note").filter_map(|e| e["text"].as_str().map(str::to_owned)).collect()
}

#[test]
fn a_server_that_needs_a_sign_in_is_signed_in_from_the_block() {
    let d = Daemon::child();
    // Claude Code's settings: vanta is the user's, over HTTP, with a header
    // that must never reach the block's log.
    std::fs::write(
        d.sessions.join(".claude.json"),
        json!({ "mcpServers": { "vanta": { "type": "http", "url": "https://mcp.example/vanta", "headers": { "X-Key": "sekrit-2392" } } } })
            .to_string(),
    )
    .unwrap();
    std::fs::write(
        d.sessions.join("needs-auth"),
        json!([{ "name": "vanta", "source": "user" }, { "name": "claude.ai Gmail", "source": "claudeai" }]).to_string(),
    )
    .unwrap();
    let config = json!({
        "agent": "claude", "command": [PYTHON, fake()], "cwd": d.sessions,
        "claude_config_dir": d.sessions, "prompt": "hello",
    });
    let id = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(id, "idle");

    // Its turn's init said which servers need a sign-in.
    let s = d.state(id);
    let list = auth(&s);
    assert_eq!(list.len(), 2, "{s}");
    assert_eq!(server(&list, "vanta")["phase"], "needs");
    let gmail = server(&list, "claude.ai Gmail");
    assert_eq!(
        (gmail["claude_ai"].as_bool(), gmail["url"].as_str()),
        (Some(true), Some("https://claude.ai/settings/connectors"))
    );
    assert!(s["mcp_auth"]["machine"].is_string(), "{s}");

    // A claude.ai connector signs in on claude.ai, and one it hasn't isn't.
    let (status, body) =
        d.raw("POST", &format!("/api/blocks/{id}/call/mcp_sign_in"), Some(json!({ "server": "claude.ai Gmail" })));
    assert_ne!(status, 200);
    assert!(body.contains("claude.ai connector"), "{body}");
    let (status, _) = d.raw("POST", &format!("/api/blocks/{id}/call/mcp_sign_in"), Some(json!({ "server": "nope" })));
    assert_ne!(status, 200);

    // Asked while it works, it waits for the turn to end.
    d.call(id, "send", json!({ "text": "slow" }));
    d.wait_for("the turn to run", || d.state(id)["status"] == "working");
    let r = d.call(id, "mcp_sign_in", json!({ "server": "vanta" }));
    assert_eq!(r["after_turn"], true, "{r}");
    assert_eq!(server(&auth(&d.state(id)), "vanta")["phase"], "after_turn");
    d.call(id, "cancel", json!({}));

    // Then the session reopens with vanta, and its link is the block's ask.
    let ask = d.get(&format!("/api/panes/{id}/wait?until=needs-input&timeout=20"))["ask"].clone();
    assert_eq!(
        (ask["kind"].as_str(), ask["url"].as_str()),
        (Some("url"), Some("https://example.com/oauth/vanta")),
        "{ask}"
    );
    let s = d.state(id);
    let vanta = server(&auth(&s), "vanta").clone();
    assert_eq!((vanta["phase"].as_str(), vanta["ask"].as_str()), (Some("open"), ask["id"].as_str()), "{s}");
    let n = notes(&s);
    assert!(n.iter().any(|t| t == "Signs in to vanta after this turn"), "{n:?}");
    // The reopened session has it, with its settings' config.
    let mcp: Vec<Value> = std::fs::read_dir(&d.sessions)
        .unwrap()
        .flatten()
        .filter(|f| f.file_name().to_string_lossy().starts_with("fake-"))
        .filter_map(|f| serde_json::from_slice::<Value>(&std::fs::read(f.path()).ok()?).ok())
        .find_map(|v| v["mcp"].as_array().cloned())
        .unwrap();
    let got = mcp.iter().find(|m| m["name"] == "vanta").unwrap_or_else(|| panic!("{mcp:?}"));
    assert_eq!(got["url"], "https://mcp.example/vanta");

    // Opening the link (as the strip and the card do) signs in.
    d.call(id, "answer", json!({ "id": ask["id"] }));
    d.wait_for("the sign-in to finish", || auth(&d.state(id)).iter().all(|s| s["name"] != "vanta"));
    assert!(notes(&d.state(id)).iter().any(|t| t == "Signed in to vanta"));
    // The next turn's init says so too; the connector is still to do.
    d.call(id, "send", json!({ "text": "hello" }));
    d.wait(id, "idle");
    let list = auth(&d.state(id));
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0]["name"], "claude.ai Gmail");

    // The header's value never reached the log; the init's tools weren't kept.
    for f in std::fs::read_dir(d.state.join("blocks").join(id.to_string())).unwrap().flatten() {
        let text = String::from_utf8_lossy(&std::fs::read(f.path()).unwrap_or_default()).into_owned();
        assert!(!text.contains("sekrit-2392"), "{}", f.path().display());
        assert!(!text.contains(r#""tools":["Bash""#), "{}", f.path().display());
    }
}

/// Arugula #2414: servers hidden in one block are hidden in every block on
/// the machine, and kept in its state dir; one the agent asks to sign in to
/// (Claude Code's sign-in stub) still shows; show brings them back.
#[test]
fn hidden_servers_stay_hidden_in_every_block_unless_the_agent_needs_one() {
    let d = Daemon::child();
    std::fs::write(
        d.sessions.join("needs-auth"),
        json!([{ "name": "vanta", "source": "user" }, { "name": "claude.ai Gmail", "source": "claudeai" }]).to_string(),
    )
    .unwrap();
    let config = json!({
        "agent": "claude", "command": [PYTHON, fake()], "cwd": d.sessions,
        "claude_config_dir": d.sessions, "prompt": "hello",
    });
    let a = d.open_with(json!({ "type": "agent", "config": config.clone() }));
    let b = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(a, "idle");
    d.wait(b, "idle");
    let hidden = |id: u64, name: &str| server(&auth(&d.state(id)), name)["hidden"].clone();
    assert_eq!(hidden(b, "claude.ai Gmail"), false);

    // An agent on the person's CLI can't hide its own sign-in prompts.
    for (method, args) in [("mcp_hide", json!({ "servers": ["vanta"] })), ("mcp_show", json!({}))] {
        assert_eq!(as_agent(&d, &format!("/api/blocks/{a}/call/{method}"), &args), 403, "{method}");
    }
    assert_eq!(hidden(b, "vanta"), false);

    // Hidden in one block, it's hidden in the other at once, and kept.
    let (status, _) = d.raw("POST", &format!("/api/blocks/{a}/call/mcp_hide"), Some(json!({ "servers": [] })));
    assert_ne!(status, 200);
    d.call(a, "mcp_hide", json!({ "servers": ["vanta", "claude.ai Gmail"] }));
    d.wait_for("the other block to hide them", || hidden(b, "vanta") == true && hidden(b, "claude.ai Gmail") == true);
    let kept: Value = serde_json::from_slice(&std::fs::read(d.state.join("mcp-hidden.json")).unwrap()).unwrap();
    assert_eq!(kept, json!(["claude.ai Gmail", "vanta"]));

    // The agent asks to sign in to one: in its block, it's needed.
    d.call(b, "send", json!({ "text": "authenticate claude_ai_Gmail" }));
    d.wait(b, "idle");
    let gmail = server(&auth(&d.state(b)), "claude.ai Gmail").clone();
    assert_eq!((gmail["hidden"].as_bool(), gmail["needed"].as_bool()), (Some(true), Some(true)), "{gmail}");
    assert_eq!(server(&auth(&d.state(b)), "vanta")["needed"], false);
    assert_eq!(server(&auth(&d.state(a)), "claude.ai Gmail")["needed"], false);

    // Shown again, everywhere.
    d.call(b, "mcp_show", json!({}));
    d.wait_for("both blocks to show them", || {
        [a, b].iter().all(|&id| auth(&d.state(id)).iter().all(|s| s["hidden"] == false))
    });
}

/// A request as an agent on the person's CLI sends it (`X-Arugula-Agent`):
/// its status.
fn as_agent(d: &Daemon, path: &str, body: &Value) -> u16 {
    use std::io::{Read, Write};
    let mut s = std::os::unix::net::UnixStream::connect(d.sock()).unwrap();
    let body = body.to_string();
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/json\r\nX-Arugula-Agent: 1\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out.split_whitespace().nth(1).unwrap().parse().unwrap()
}
