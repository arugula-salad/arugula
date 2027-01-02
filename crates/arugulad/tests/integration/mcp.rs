//! M16: Arugula as MCP tools, against the real daemon. An rmcp client
//! through `arugula mcp` (the stdio bridge on the Unix socket) and over
//! HTTP with client tokens; and an agent block (`fake_acp.py`) using the
//! server Arugula hands it, scoped to its tab: a dev server and a browser
//! block beside itself, other tabs refused, and a second agent started,
//! waited on and answered. (An agent block in a VM, through the relay the
//! daemon opens into it, ran against a wispd on this host and went with
//! the Sprites adapter.)

// Over the daemon's Unix socket; Windows gets its named pipe in M56 (#219).
#![cfg(unix)]

use crate::agentd;
use crate::replay;

use std::{
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use agentd::*;
use rmcp::{
    ClientHandler, RoleClient, ServiceExt,
    model::{
        CallToolRequestParams, CallToolResult, ClientCapabilities, ClientConfig, Implementation, NumberOrString,
        ProgressNotificationParam, ProgressToken, RequestMetaObject,
    },
    service::{NotificationContext, RunningService},
    transport::{
        StreamableHttpClientTransport, TokioChildProcess, streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use serde_json::{Value, json};

/// The forge's two tools, which a build without the forge doesn't list.
const NO_FORGE: usize = if cfg!(feature = "forge") { 0 } else { 3 };

fn cli_bin() -> PathBuf {
    arugula_testkit::arugula_cli!().to_path_buf()
}

/// An MCP client that names itself, and counts progress notifications.
#[derive(Clone)]
struct Client {
    name: &'static str,
    progress: Arc<AtomicUsize>,
    /// `notifications/tools/list_changed` received.
    list_changed: Arc<AtomicUsize>,
}

impl Client {
    fn named(name: &'static str) -> Self {
        Self { name, progress: Default::default(), list_changed: Default::default() }
    }
}

impl ClientHandler for Client {
    fn get_info(&self) -> ClientConfig {
        ClientConfig::new(ClientCapabilities::default(), Implementation::new(self.name, "1"))
    }

    async fn on_progress(&self, _p: ProgressNotificationParam, _c: NotificationContext<RoleClient>) {
        self.progress.fetch_add(1, Ordering::Relaxed);
    }

    async fn on_tool_list_changed(&self, _c: NotificationContext<RoleClient>) {
        self.list_changed.fetch_add(1, Ordering::Relaxed);
    }
}

type Session = RunningService<RoleClient, Client>;

/// `arugula mcp` against the daemon's socket, as Claude Code or Codex
/// would start it.
async fn bridge(d: &Daemon, client: Client) -> Session {
    bridge_in(d, client, None).await
}

/// The same, started from a terminal pane (`$ARUGULA_PANE`), or from
/// none: not the pane this test runs in, if it runs in one.
async fn bridge_in(d: &Daemon, client: Client, pane: Option<u64>) -> Session {
    let mut cmd = tokio::process::Command::new(cli_bin());
    arugula_testkit::scrub_env(cmd.as_std_mut());
    cmd.arg("--socket").arg(d.sock()).arg("mcp").env_remove("ARUGULA_PANE");
    if let Some(p) = pane {
        cmd.env("ARUGULA_PANE", p.to_string());
    }
    client.serve(TokioChildProcess::new(cmd).unwrap()).await.expect("connecting through arugula mcp")
}

/// `/mcp` over TCP, with a bearer token.
async fn http(d: &Daemon, token: &str, client: Client) -> Result<Session, String> {
    let config =
        StreamableHttpClientTransportConfig::with_uri(format!("http://127.0.0.1:{}/mcp", d.port)).auth_header(token);
    client.serve(StreamableHttpClientTransport::from_config(config)).await.map_err(|e| e.to_string())
}

async fn call_raw(s: &Session, tool: &str, args: Value) -> CallToolResult {
    let params =
        CallToolRequestParams::new(tool.to_owned()).with_arguments(args.as_object().cloned().unwrap_or_default());
    let mut params = params;
    params.meta = Some(RequestMetaObject::with_progress_token(ProgressToken(NumberOrString::String("t".into()))));
    s.call_tool(params).await.unwrap_or_else(|e| panic!("{tool}: {e}"))
}

/// A tool's structured result; panics if it failed.
async fn call(s: &Session, tool: &str, args: Value) -> Value {
    let r = call_raw(s, tool, args.clone()).await;
    assert_ne!(r.is_error, Some(true), "{tool} {args}: {:?}", r.content);
    let v = r.structured_content.expect("structured content");
    assert!(v["summary"].is_string(), "every result says what happened: {v}");
    v
}

/// A tool's error sentence; panics if it worked.
async fn refused(s: &Session, tool: &str, args: Value) -> String {
    let r = call_raw(s, tool, args.clone()).await;
    assert_eq!(r.is_error, Some(true), "{tool} {args} should fail: {:?}", r.structured_content);
    r.content.iter().filter_map(|c| c.as_text().map(|t| t.text.clone())).collect()
}

/// The kinds a grouped tool lists (`show`'s, say).
fn kinds(tools: &[rmcp::model::Tool], tool: &str) -> Vec<String> {
    let t = tools.iter().find(|t| t.name == tool).unwrap_or_else(|| panic!("no {tool}"));
    let kinds = t.input_schema.get("properties").and_then(|p| p.get("kind")).and_then(|k| k.get("enum"));
    kinds.and_then(Value::as_array).into_iter().flatten().filter_map(|k| k.as_str().map(str::to_owned)).collect()
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

#[tokio::test(flavor = "multi_thread")]
async fn tools_through_the_stdio_bridge() {
    let d = Daemon::child_env(&[], &[("ARUGULA_MCP_PROGRESS_MS", "200")]);
    let client = Client::named("claude-code");
    let progress = client.progress.clone();
    let s = bridge(&d, client).await;

    // The tools, with honest annotations: grouped by kind (#349).
    let tools = s.list_all_tools().await.unwrap();
    assert_eq!(tools.len(), 49 - NO_FORGE);
    // Studio apps and chant workspaces aren't listed without their flags,
    // and a caller who names one is told how to turn it on (#347); a build
    // without Labs says it isn't built. Daemon-side Managoat was removed: its
    // kinds aren't listed, and a caller who names one is told where cloud
    // agents went. The thread tools are control's conversations (M198),
    // everyone's.
    for name in ["read_thread", "search_threads", "post_thread"] {
        assert!(tools.iter().any(|t| t.name == name), "{name} isn't listed");
    }
    for (tool, kind) in [("show", "app"), ("show", "workspace")] {
        assert!(!kinds(&tools, tool).contains(&kind.to_owned()), "{tool} kind {kind} is listed");
    }
    for (tool, kind) in [("show", "managoat"), ("list", "managoat_agents"), ("list", "managoat_agent")] {
        assert!(!kinds(&tools, tool).contains(&kind.to_owned()), "{tool} kind {kind}");
    }
    let said = refused(&s, "list", json!({ "kind": "managoat_agent", "name": "nobody" })).await;
    assert!(said.contains("Cloud workspaces in your Arugula projects") && said.contains("cloud_workspaces"), "{said}");
    let ro = |n: &str| tools.iter().find(|t| t.name == n).unwrap().annotations.as_ref().unwrap().read_only_hint;
    assert_eq!(
        (ro("read_output"), ro("wait"), ro("run"), ro("close")),
        (Some(true), Some(true), Some(false), Some(false))
    );

    // Run and wait: the exit code and the last lines.
    let dir = d.sessions.join("repo");
    std::fs::create_dir_all(&dir).unwrap();
    let r = call(&s, "run", json!({ "command": "echo built-$((6*7))", "cwd": dir, "wait": true, "timeout": 20 })).await;
    assert_eq!((r["state"].as_str(), r["exit"].as_i64()), (Some("done"), Some(0)), "{r}");
    assert!(r["last_lines"].as_str().unwrap().contains("built-42"), "{r}");
    let pane = r["pane"].as_u64().unwrap();

    // It says who started it, in the pane and in history.
    let info = d.get("/api/panes").as_array().unwrap().iter().find(|p| p["id"] == pane).cloned().unwrap();
    assert_eq!(info["started_by"]["by"], "mcp:claude-code", "{info}");
    let failed = call(&s, "run", json!({ "command": "ls /nonexistent-m16", "cwd": dir, "wait": true })).await;
    // GNU ls exits 2 for a missing path, BSD ls (macOS) 1.
    let ls = Command::new("ls").arg("/nonexistent-m16").output().unwrap().status.code();
    assert_eq!(failed["exit"].as_i64(), ls.map(i64::from), "{failed}");
    let h = call(&s, "history", json!({ "failed": true, "cwd": dir })).await;
    let cmds = h["commands"].as_array().unwrap();
    assert_eq!(cmds.len(), 1, "{h}");
    assert_eq!(
        (cmds[0]["command"].as_str(), cmds[0]["by"].as_str()),
        (Some("ls /nonexistent-m16"), Some("mcp:claude-code"))
    );
    assert_eq!(cmds[0]["kind"], "command", "{h}");
    // Nothing here is an answer, and a kind that doesn't exist says so.
    let h = call(&s, "history", json!({ "kind": "answer", "cwd": dir })).await;
    assert!(h["commands"].as_array().unwrap().is_empty(), "{h}");
    let h = call(&s, "history", json!({ "kind": "command", "cwd": dir })).await;
    assert!(!h["commands"].as_array().unwrap().is_empty(), "{h}");
    let e = refused(&s, "history", json!({ "kind": "nope" })).await;
    assert!(e.contains("command, answer, agent or action"), "{e}");

    // Paged output: a long command's, a page at a time, all of it.
    let r = call(&s, "run", json!({ "command": "seq 1 4000", "wait": true })).await;
    let p = r["pane"].as_u64().unwrap();
    let mut text = String::new();
    let mut page = call(&s, "read_output", json!({ "pane": p, "last_command": true, "max_chars": 1000 })).await;
    let mut pages = 1;
    while page["more"] == true {
        text.push_str(page["text"].as_str().unwrap());
        assert!(page["text"].as_str().unwrap().len() <= 1000);
        page = call(
            &s,
            "read_output",
            json!({ "pane": p, "last_command": true, "offset": page["next_offset"], "max_chars": 1000 }),
        )
        .await;
        pages += 1;
    }
    text.push_str(page["text"].as_str().unwrap());
    let want: String = (1..=4000).map(|n| format!("{n}\n")).collect();
    assert!(pages > 10, "{pages} pages");
    assert_eq!(text.trim_start_matches("seq 1 4000\n"), want);

    // A long call: progress while it waits, then "still running" with
    // where to pick up; the agent calls again.
    let r = call(&s, "run", json!({ "command": "sleep 30" })).await;
    let p = r["pane"].as_u64().unwrap();
    // Running, not only typed: a ^C while bash is still expanding PS0 (its
    // command-start mark) cancels the line without a command end to wait
    // for.
    d.wait_for("sleep 30 to start", || {
        d.get("/api/panes").as_array().unwrap().iter().any(|x| x["id"] == p && x["current"]["text"] == "sleep 30")
    });
    let before = progress.load(Ordering::Relaxed);
    let w = call(&s, "wait", json!({ "pane": p, "until": "command_end", "timeout": 1.5 })).await;
    assert_eq!(w["state"], "still running", "{w}");
    assert!(w["next_offset"].is_u64() && w["summary"].as_str().unwrap().contains("sleep 30"), "{w}");
    assert!(progress.load(Ordering::Relaxed) > before, "progress while waiting");
    call(&s, "send_input", json!({ "pane": format!("%{p}"), "keys": ["C-c"] })).await;
    let w = call(&s, "wait", json!({ "pane": p, "until": "command_end", "timeout": 10 })).await;
    assert_eq!((w["state"].as_str(), w["exit"].as_i64()), (Some("done"), Some(130)), "{w}");

    // Typing, and matching what comes out.
    call(&s, "send_input", json!({ "pane": p, "text": "echo typed-$((2+2))" })).await;
    let m = call(&s, "wait", json!({ "pane": p, "until": "match", "pattern": "typed-4", "timeout": 10 })).await;
    assert_eq!(m["match"], "typed-4", "{m}");
    let screen = call(&s, "read_output", json!({ "pane": p, "screen": true })).await;
    assert!(screen["text"].as_str().unwrap().contains("typed-4"), "{screen}");
    // Its name before #349 is gone.
    assert!(tools.iter().all(|t| t.name != "capture_screen"));
    assert!(refused(&s, "capture_screen", json!({ "pane": p })).await.contains("no tool"));

    // list, search, and the resources.
    let l = call(&s, "list", json!({})).await;
    assert!(
        l["panes"].as_array().unwrap().iter().any(|e| e["pane"] == p && e["started_by"] == "mcp:claude-code"),
        "{l}"
    );
    let hits = call(&s, "history", json!({ "kind": "output", "pattern": "built-42" })).await;
    assert!(hits["hits"].as_array().unwrap().iter().any(|h| h["pane"] == pane), "{hits}");
    // A grouped tool says what's wrong with a call.
    let why = refused(&s, "show", json!({ "port": 1 })).await;
    assert!(why.contains("show needs a kind"), "{why}");
    let why = refused(&s, "history", json!({ "kind": "output", "pattern": "x", "failed": true })).await;
    assert!(why.contains("failed isn't an argument of history kind output"), "{why}");
    let templates = s.list_all_resource_templates().await.unwrap();
    assert_eq!(templates.len(), 3);
    let res = s
        .read_resource(rmcp::model::ReadResourceRequestParams::new(format!("arugula://pane/{pane}/output")))
        .await
        .unwrap();
    assert!(format!("{:?}", res.contents).contains("built-42"));

    // A file.
    std::fs::write(dir.join("notes.txt"), "line one\nline two\n").unwrap();
    let f = call(&s, "read_file", json!({ "path": "notes.txt", "pane": pane })).await;
    assert_eq!(f["text"], "line one\nline two\n", "{f}");

    // Closed: an error that says what happened, and its output still reads.
    call(&s, "close", json!({ "pane": pane })).await;
    d.wait_for("it to close", || !d.get("/api/panes").as_array().unwrap().iter().any(|x| x["id"] == pane));
    let why = refused(&s, "wait", json!({ "pane": pane, "until": "exit" })).await;
    assert!(why.contains(&format!("pane %{pane} is gone")) && why.contains("exited 0"), "{why}");
    let gone = call(&s, "read_output", json!({ "pane": pane })).await;
    assert!(gone["text"].as_str().unwrap().contains("built-42"), "{gone}");
    s.cancel().await.unwrap();
}

/// #580: a tool that always answers with one type lists it as its
/// `outputSchema`, and a client may refuse an answer that doesn't fit it. So
/// what the real server sends fits what the real server lists, in each shape
/// `run` answers with, and in the others.
/// What `send_input` types arrives as the text, then the Enter on its own
/// (#573): a TUI such as Claude Code reads one burst as a paste, so an Enter
/// in it stays unsubmitted. A shell would submit either way, so the pane
/// runs a program that prints each read it gets.
#[tokio::test(flavor = "multi_thread")]
async fn send_input_enter_is_a_write_of_its_own() {
    let d = Daemon::child_env(&[], &[]);
    let s = bridge(&d, Client::named("claude-code")).await;
    let script = d.sessions.join("reads.py");
    std::fs::write(
        &script,
        "import os, sys, tty\ntty.setraw(0)\nsys.stdout.write('READY\\r\\n'); sys.stdout.flush()\n\
         while True:\n    b = os.read(0, 4096)\n    sys.stdout.write('GOT %r\\r\\n' % b); sys.stdout.flush()\n",
    )
    .unwrap();
    let r = call(&s, "run", json!({ "command": format!("python3 {}", script.display()) })).await;
    let p = r["pane"].as_u64().unwrap();
    call(&s, "wait", json!({ "pane": p, "until": "match", "pattern": "READY", "timeout": 20 })).await;
    call(&s, "send_input", json!({ "pane": p, "text": "hello" })).await;
    call(&s, "wait", json!({ "pane": p, "until": "match", "pattern": "GOT b'\\\\r'", "timeout": 10 })).await;
    let screen = call(&s, "read_output", json!({ "pane": p, "screen": true })).await;
    let screen = screen["text"].as_str().unwrap();
    let text = screen.find("GOT b'hello'").unwrap_or_else(|| panic!("the text is one read: {screen}"));
    let enter = screen.find("GOT b'\\r'").unwrap_or_else(|| panic!("the Enter is one read: {screen}"));
    assert!(text < enter, "{screen}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_tool_answers_fits_the_output_schema_it_lists() {
    let d = Daemon::child();
    let s = bridge(&d, Client::named("claude-code")).await;
    let tools = s.list_all_tools().await.unwrap();
    // The grouped tools and the ones that answer in more than one shape list none.
    for name in ["list", "show", "send_input", "attach", "read_output", "wait", "history", "prompt_agent"] {
        let t = tools.iter().find(|t| t.name == name).unwrap_or_else(|| panic!("no {name}"));
        assert!(t.output_schema.is_none(), "{name} lists an outputSchema");
    }
    let schema = |name: &str| {
        let t = tools.iter().find(|t| t.name == name).unwrap_or_else(|| panic!("no {name}"));
        let schema = t.output_schema.as_ref().unwrap_or_else(|| panic!("{name} lists no outputSchema"));
        assert_eq!(schema.get("type"), Some(&json!("object")), "{name}: MCP wants an object at the root");
        Value::Object((**schema).clone())
    };
    let fits = |name: &str, answer: &Value| {
        if let Err(e) = arugula_testkit::schema::conforms(answer, &schema(name)) {
            panic!("{name} answered {answer}, which doesn't fit its outputSchema: {e}");
        }
    };

    let dir = d.sessions.join("repo");
    std::fs::create_dir_all(&dir).unwrap();
    let started = call(&s, "run", json!({ "cwd": dir })).await;
    assert_eq!(started["state"], "started", "{started}");
    fits("run", &started);
    let done =
        call(&s, "run", json!({ "command": "echo fits-$((6*7))", "cwd": dir, "wait": true, "timeout": 20 })).await;
    assert_eq!(done["state"], "done", "{done}");
    fits("run", &done);
    let slow = call(&s, "run", json!({ "command": "sleep 30", "cwd": dir, "wait": true, "timeout": 1 })).await;
    assert_eq!(slow["state"], "still running", "{slow}");
    fits("run", &slow);

    std::fs::write(dir.join("notes.txt"), "line one\nline two\n").unwrap();
    let pane = done["pane"].as_u64().unwrap();
    fits("read_file", &call(&s, "read_file", json!({ "path": "notes.txt", "pane": pane })).await);
    for p in [&started, &done, &slow] {
        fits("close", &call(&s, "close", json!({ "pane": p["pane"] })).await);
    }

    s.cancel().await.unwrap();
}

/// `show`'s blocks (#349): a diff of a repository and a file at a line, by
/// kind, as show_changes and show_file did.
#[tokio::test(flavor = "multi_thread")]
async fn show_opens_each_kind_of_block() {
    let d = Daemon::child();
    let s = bridge(&d, Client::named("claude-code")).await;
    let repo = d.sessions.join("shown");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    };
    git(&["init", "-q"]);
    std::fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();
    git(&["add", "a.txt"]);
    git(&["commit", "-qm", "a"]);
    std::fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").unwrap();

    let c = call(&s, "show", json!({ "kind": "changes", "repo": repo })).await;
    let files = c["files"].as_array().unwrap();
    assert_eq!((files.len(), files[0]["path"].as_str(), files[0]["add"].as_u64()), (1, Some("a.txt"), Some(1)), "{c}");
    let diff = d.get(&format!("/api/blocks/{}", c["block"]))["info"]["type"].clone();
    assert_eq!(diff, "diff");

    let path = repo.join("a.txt").display().to_string();
    let f = call(&s, "show", json!({ "kind": "file", "path": path, "line": 2 })).await;
    let info = d.get(&format!("/api/blocks/{}", f["block"]))["info"].clone();
    assert_eq!(info["type"], "file", "{info}");
    assert!(f["summary"].as_str().unwrap().contains("at line 2"), "{f}");

    // And a PR or issue block is what read_forge and draft take.
    let why = refused(&s, "read_forge", json!({ "block": f["block"] })).await;
    assert!(why.contains("isn't a PR or issue block"), "{why}");
    let why = refused(&s, "draft", json!({ "kind": "comment", "block": f["block"], "body": "hi" })).await;
    assert!(why.contains("isn't a PR or issue block"), "{why}");
    s.cancel().await.unwrap();
}

/// As Claude Code speaks it (2026-07-28, stateless, `server/discover`), on
/// the daemon's socket.
#[tokio::test(flavor = "multi_thread")]
async fn stateless_clients_get_the_cache_hints_claude_code_wants() {
    use rmcp::{
        ClientLifecycleMode, ClientServiceExt,
        model::{CacheScope, ProtocolVersion},
    };
    let d = Daemon::child();
    let sock = d.sock().display().to_string();
    let transport = StreamableHttpClientTransport::from_unix_socket(sock.as_str(), "http://localhost/mcp");
    let s = Client::named("claude-code")
        .serve_with_lifecycle(
            transport,
            ClientLifecycleMode::Discover { preferred_versions: vec![ProtocolVersion::V_2026_07_28] },
        )
        .await
        .unwrap();
    // Without ttlMs and cacheScope, Claude Code 2.1.287 refuses the list
    // (and retries it, then gives up: no tools).
    let tools = s.list_tools(None).await.unwrap();
    assert_eq!((tools.ttl_ms, tools.cache_scope), (Some(0), Some(CacheScope::Private)));
    assert_eq!(tools.tools.len(), 49 - NO_FORGE, "without labs");
    let t = s.list_resource_templates(None).await.unwrap();
    assert_eq!((t.ttl_ms, t.cache_scope), (Some(0), Some(CacheScope::Private)));
    let r = call(&s, "run", json!({ "command": "echo stateless", "wait": true })).await;
    assert_eq!(r["exit"], 0);
    let info = d.get(&format!("/api/blocks/{}", r["pane"]))["info"].clone();
    assert_eq!(info["started_by"]["by"], "mcp:claude-code", "the name from each request's _meta");
    s.cancel().await.unwrap();
}

/// #379: a Claude Code with a login of its own (`CLAUDE_CONFIG_DIR`, as a
/// second account has) starts agents through `arugula mcp` that use that
/// login, not the daemon's default one.
#[tokio::test(flavor = "multi_thread")]
async fn start_agent_gives_the_agent_its_callers_login() {
    let d = Daemon::child();
    let theirs = d.sessions.join("second-account");
    let mut cmd = tokio::process::Command::new(cli_bin());
    arugula_testkit::scrub_env(cmd.as_std_mut());
    cmd.arg("--socket").arg(d.sock()).arg("mcp").env_remove("ARUGULA_PANE").env("CLAUDE_CONFIG_DIR", &theirs);
    let s = Client::named("claude-code").serve(TokioChildProcess::new(cmd).unwrap()).await.unwrap();
    let args = json!({ "agent": "acp", "command": format!("python3 {}", fake()), "prompt": "env CLAUDE_CONFIG_DIR",
        "cwd": d.sessions });
    let b = call(&s, "start_agent", args).await["block"].as_u64().unwrap();
    call(&s, "wait", json!({ "pane": b, "until": "idle", "timeout": 30 })).await;
    let t = call(&s, "read_output", json!({ "pane": b })).await;
    let want = format!("ENV CLAUDE_CONFIG_DIR={}", theirs.display());
    assert!(t["text"].as_str().unwrap().contains(&want), "{t}");
    s.cancel().await.unwrap();
}

/// Arugula #836: `start_agent` says which MCP servers the new agent has and
/// whether Arugula's own is one (and why not, for a chat, which has none);
/// the agent block's state says the same, and neither carries a token.
#[tokio::test(flavor = "multi_thread")]
async fn start_agent_says_which_mcp_servers_the_agent_has() {
    let d = Daemon::child();
    let s = bridge(&d, Client::named("claude-code")).await;
    let args = json!({ "agent": "acp", "command": format!("python3 {}", fake()), "prompt": "hello",
        "cwd": d.sessions });
    let r = call(&s, "start_agent", args).await;
    assert_eq!(r["mcp"]["arugula"], true, "{r}");
    assert!(r["mcp"]["servers"].as_array().unwrap().iter().any(|n| n == "arugula"), "{r}");
    assert!(r["mcp"]["grants"].as_array().unwrap().is_empty(), "no control here, so no grants: {r}");
    assert!(r["mcp"]["grants_note"].as_str().unwrap().contains("isn't joined"), "{r}");
    let b = r["block"].as_u64().unwrap();
    let st = d.get(&format!("/api/blocks/{b}"))["state"].clone();
    assert_eq!(st["mcp"]["arugula"], true, "describe says it too: {st}");
    assert_eq!(st["mcp"]["servers"], r["mcp"]["servers"]);
    assert!(!st["mcp"].to_string().contains("Bearer") && !st["mcp"].to_string().contains("token"), "{st}");

    let c = call(&s, "start_agent", json!({ "chat": true, "prompt": "hi" })).await;
    assert_eq!(c["mcp"]["arugula"], false, "{c}");
    assert!(c["mcp"]["servers"].as_array().unwrap().is_empty(), "{c}");
    assert!(c["mcp"]["note"].as_str().unwrap().contains("no tools"), "{c}");
    s.cancel().await.unwrap();
}

/// Runs `git ARGS` in `dir` (a throwaway repo), as a test identity.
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

/// AR-2 (#1476): `start_agent {worktree}` makes a worktree and branch and
/// runs the agent in it; `close` keeps it while a file is uncommitted, and
/// removes it, and its local branch, once the branch is merged into its
/// base (a bare repo as `origin`).
#[tokio::test(flavor = "multi_thread")]
async fn start_agent_owns_a_worktree_and_close_keeps_unmerged_work() {
    let d = Daemon::child();
    // git prints real paths: macOS's temp dir is under a symlink.
    let tmp = std::env::temp_dir().join(format!("arugula-ar2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let tmp = tmp.canonicalize().unwrap();
    git(&tmp, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
    git(&tmp, &["init", "-q", "-b", "main", "work"]);
    let work = tmp.join("work");
    git(&work, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&work, &["remote", "add", "origin", tmp.join("origin.git").to_str().unwrap()]);
    git(&work, &["push", "-q", "origin", "main"]);

    let s = bridge(&d, Client::named("claude-code")).await;
    let start = |branch: &str, prompt: &str| {
        json!({ "agent": "acp", "command": format!("python3 {}", fake()), "prompt": prompt,
            "cwd": work, "worktree": { "branch": branch } })
    };

    // An agent in a worktree of its own: its file lands there.
    let r = call(&s, "start_agent", start("feat-a", "write dirty.txt")).await;
    let a = r["block"].as_u64().unwrap();
    let wa = work.join(".arugula/worktrees/feat-a");
    assert!(r["summary"].as_str().unwrap().contains(wa.to_str().unwrap()), "{r}");
    call(&s, "wait", json!({ "pane": a, "until": "idle", "timeout": 30 })).await;
    assert_eq!(d.state(a)["cwd"], wa.to_str().unwrap());
    // Every answer about the block says where its worktree is.
    let want = wa.to_str().unwrap();
    let w = call(&s, "wait", json!({ "pane": a, "until": "idle", "timeout": 30 })).await;
    assert_eq!(w["turn"]["work"]["worktree"], want, "{w}");
    let l = call(&s, "list", json!({})).await;
    let row = l["panes"].as_array().unwrap().iter().find(|e| e["pane"] == a).unwrap();
    assert_eq!(row["worktree"], want, "{l}");
    assert_eq!(d.state(a)["worktree"], want);
    assert!(wa.join("dirty.txt").exists());

    // The same branch again is refused, not reused.
    let why = refused(&s, "start_agent", start("feat-a", "hello")).await;
    assert!(why.contains("exists already"), "{why}");

    // An uncommitted file: closed, but kept, with the reason.
    let r = call(&s, "close", json!({ "pane": a })).await;
    assert_eq!(r["worktree"]["outcome"], "kept", "{r}");
    assert_eq!(r["worktree"]["path"], want, "{r}");
    assert!(r["worktree"]["why"].as_str().unwrap().contains("1 uncommitted file"), "{r}");
    assert!(r["summary"].as_str().unwrap().contains("kept worktree"), "{r}");
    assert!(wa.join("dirty.txt").exists());
    assert!(!git(&work, &["branch", "--list", "feat-a"]).is_empty());

    // Merged into origin's main: removed, with its local branch.
    let r = call(&s, "start_agent", start("feat-b", "hello")).await;
    let b = r["block"].as_u64().unwrap();
    let wb = work.join(".arugula/worktrees/feat-b");
    call(&s, "wait", json!({ "pane": b, "until": "idle", "timeout": 30 })).await;
    git(&wb, &["commit", "-q", "--allow-empty", "-m", "work"]);
    git(&wb, &["push", "-q", "origin", "feat-b:feat-b"]);
    let r = call(&s, "close", json!({ "pane": b })).await;
    assert_eq!(r["worktree"]["outcome"], "kept", "pushed, but not merged yet: {r}");
    assert!(r["worktree"]["why"].as_str().unwrap().contains("not merged"), "{r}");
    let c = call(&s, "start_agent", start("feat-c", "hello")).await["block"].as_u64().unwrap();
    let wc = work.join(".arugula/worktrees/feat-c");
    call(&s, "wait", json!({ "pane": c, "until": "idle", "timeout": 30 })).await;
    git(&wc, &["commit", "-q", "--allow-empty", "-m", "work"]);
    git(&wc, &["push", "-q", "origin", "feat-c:feat-c"]);
    git(&wc, &["push", "-q", "origin", "feat-c:main"]);
    let r = call(&s, "close", json!({ "pane": c })).await;
    assert_eq!(r["worktree"]["outcome"], "removed", "{r}");
    assert!(!wc.exists());
    assert!(git(&work, &["branch", "--list", "feat-c"]).is_empty());
    // ...and origin's branch is not touched.
    assert!(!git(&tmp.join("origin.git"), &["branch", "--list", "feat-c"]).is_empty());

    s.cancel().await.unwrap();
    // Git won't remove a worktree with work in it; the test does.
    let _ = std::fs::remove_dir_all(&tmp);
}

/// #629: `start_agent {title}` names the block.
#[tokio::test(flavor = "multi_thread")]
async fn start_agent_names_the_block() {
    let d = Daemon::child();
    let s = bridge(&d, Client::named("claude-code")).await;
    let args = json!({ "agent": "acp", "command": format!("python3 {}", fake()), "prompt": "hello",
        "title": "Parser lane", "cwd": d.sessions });
    let b = call(&s, "start_agent", args).await["block"].as_u64().unwrap();
    call(&s, "wait", json!({ "pane": b, "until": "idle", "timeout": 30 })).await;
    assert_eq!(d.state(b)["title"], "Parser lane");
    s.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_bridge_outlives_a_daemon_restart() {
    let mut d = Daemon::child();
    let s = bridge(&d, Client::named("codex")).await;
    call(&s, "list", json!({})).await;
    // Its session is gone with the daemon; the bridge opens another.
    d.stop();
    d.start();
    let l = call(&s, "list", json!({})).await;
    assert!(l["panes"].is_array());
    s.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn http_with_a_token_until_it_is_revoked() {
    let d = Daemon::child();
    // A client on another machine: a token of its own.
    let t = d.post("/api/mcp/tokens", json!({ "name": "laptop" }));
    let token = t["token"].as_str().unwrap().to_owned();
    assert!(!d.get("/api/mcp/tokens").to_string().contains(&token), "listing never shows a token");
    let s = http(&d, &token, Client::named("claude-code")).await.unwrap();
    let r = call(&s, "run", json!({ "command": "echo from-afar", "wait": true })).await;
    assert_eq!(r["exit"], 0);
    let used = d.get("/api/mcp/tokens");
    assert!(used[0]["used_ms"].is_u64(), "{used}");

    // Read-only tokens see and call the read-only tools only.
    let ro =
        d.post("/api/mcp/tokens", json!({ "name": "watcher", "scope": "read" }))["token"].as_str().unwrap().to_owned();
    let w = http(&d, &ro, Client::named("watcher")).await.unwrap();
    // (read_forge is among the read-only tools only with the forge.)
    assert_eq!(w.list_all_tools().await.unwrap().len(), 17 - NO_FORGE / 2);
    assert!(refused(&w, "run", json!({ "command": "true" })).await.contains("may only read"));
    // Grouped, a write is still a write.
    assert!(refused(&w, "show", json!({ "kind": "port", "port": 1 })).await.contains("may only read"));
    call(&w, "list", json!({ "kind": "devices" })).await;
    // #234: nor ask to invite anyone.
    let invite = json!({ "who": "tailnet:sam@example.com", "pane": 1, "note": "x" });
    assert!(refused(&w, "invite_person", invite).await.contains("may only read"));
    call(&w, "list", json!({})).await;

    // Revoked: cut off at its next call, and it can't start again.
    let (status, _) = d.raw("DELETE", "/api/mcp/tokens/laptop", None);
    assert_eq!(status, 200);
    assert!(s.call_tool(CallToolRequestParams::new("list")).await.is_err(), "revoked mid-session");
    assert!(http(&d, &token, Client::named("claude-code")).await.is_err());
    assert!(http(&d, "ilm_0000", Client::named("claude-code")).await.is_err(), "an unknown token");
    // Something that isn't a bearer token is no way around the owner's check.
    assert_eq!(post_mcp(d.port, "Basic b3duZXI6eA=="), 401);
    assert_eq!(post_mcp(d.port, "Bearer "), 401);
    call(&w, "list", json!({})).await;

    // A web page elsewhere can't use it from a browser (exact Origin).
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"x","version":"1"}}}"#;
    let res = reqwest::Client::new()
        .post(format!("http://127.0.0.1:{}/mcp", d.port))
        .header("Authorization", d.bearer())
        .header("Origin", "https://evil.example")
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json")
        .body(body)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 403);
}

/// `read_file`: a read-only token reads in a pane's directory only, and
/// no token reads the config directory or people's logins and keys, whose
/// home directory's other files stay readable.
#[tokio::test(flavor = "multi_thread")]
async fn read_file_keeps_to_what_a_token_may_read() {
    let home = std::env::temp_dir().join(format!("ilg-mcp-read-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    for (f, body) in [
        ("proj/src/main.rs", "fn main() {}\n"),
        ("notes.txt", "mine\n"),
        (".config/arugula/cli-key", "k\n"),
        (".ssh/id_ed25519", "k\n"),
        (".config/gh/hosts.yml", "k\n"),
    ] {
        std::fs::create_dir_all(home.join(f).parent().unwrap()).unwrap();
        std::fs::write(home.join(f), body).unwrap();
    }
    let home = home.canonicalize().unwrap();
    let (h, cfg) = (home.display().to_string(), home.join(".config").display().to_string());
    let d = Daemon::child_env(&[], &[("HOME", h.as_str()), ("XDG_CONFIG_HOME", cfg.as_str())]);
    let full = d.post("/api/mcp/tokens", json!({ "name": "laptop" }))["token"].as_str().unwrap().to_owned();
    let s = http(&d, &full, Client::named("claude-code")).await.unwrap();
    let proj = home.join("proj").display().to_string();
    let pane = call(&s, "run", json!({ "command": "sleep 600", "cwd": proj })).await["pane"].as_u64().unwrap();

    // A full token: the home directory, but not the logins and keys in it.
    assert_eq!(call(&s, "read_file", json!({ "path": "~/notes.txt" })).await["text"], "mine\n");
    for path in ["~/.config/arugula/cli-key", "~/.ssh/id_ed25519", "~/.config/gh/hosts.yml"] {
        assert!(refused(&s, "read_file", json!({ "path": path })).await.contains("aren't served"), "{path}");
    }

    // A read-only token: in a pane's directory, nowhere else.
    let ro =
        d.post("/api/mcp/tokens", json!({ "name": "watcher", "scope": "read" }))["token"].as_str().unwrap().to_owned();
    let w = http(&d, &ro, Client::named("watcher")).await.unwrap();
    let r = call(&w, "read_file", json!({ "pane": pane, "path": "src/main.rs" })).await;
    assert_eq!(r["text"], "fn main() {}\n");
    assert!(refused(&w, "read_file", json!({ "path": "~/notes.txt" })).await.contains("give a pane"));
    for path in ["~/notes.txt", "../notes.txt", "/etc/hostname"] {
        let why = refused(&w, "read_file", json!({ "pane": pane, "path": path })).await;
        assert!(why.contains("only what's in"), "{path}: {why}");
    }
    s.cancel().await.unwrap();
    w.cancel().await.unwrap();
    drop(d);
    let _ = std::fs::remove_dir_all(&home);
}

/// The agent's own MCP call, through the server Arugula gave it: the
/// result's structured content, or its error.
pub(crate) fn agent_mcp(d: &Daemon, agent: u64, tool: &str, args: Value) -> Result<Value, String> {
    let answers = || -> Vec<String> {
        entries(&d.state(agent))
            .into_iter()
            .filter_map(|e| e["text"].as_str().and_then(|t| t.strip_prefix("MCP ")).map(str::to_owned))
            .collect()
    };
    let before = answers().len();
    d.call(agent, "send", json!({ "text": format!("mcp {tool} {args}") }));
    let deadline = std::time::Instant::now() + Duration::from_secs(90);
    let said = loop {
        let now = answers();
        if now.len() > before {
            break now.last().cloned().unwrap();
        }
        assert!(std::time::Instant::now() < deadline, "no answer to {tool}: {}", d.state(agent));
        std::thread::sleep(Duration::from_millis(100));
    };
    let r: Value = serde_json::from_str(&said).unwrap();
    if r["isError"] == true || r.get("error").is_some() {
        return Err(r.to_string());
    }
    Ok(r["structuredContent"].clone())
}

/// A `tools/list` to `/mcp` with this Authorization: the HTTP status.
fn post_mcp(port: u16, auth: &str) -> u16 {
    use std::io::{BufRead, BufReader, Write};
    let mut c = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    c.write_all(
        format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: {auth}\r\nAccept: application/json, text/event-stream\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .as_bytes(),
    )
    .unwrap();
    let mut line = String::new();
    BufReader::new(c).read_line(&mut line).unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

fn tab_of(d: &Daemon, pane: u64) -> u64 {
    let panes = d.get("/api/panes");
    panes.as_array().unwrap().iter().find(|p| p["id"] == pane).map(|p| p["tab"].as_u64().unwrap()).expect("open")
}

#[test]
fn an_agent_block_works_in_its_own_tab() {
    let d = Daemon::child_with(&["--block-listen", "127.0.0.1:0"]);
    // Another tab, with work the agent mustn't touch.
    let other = d.post("/api/run", json!({}))["pane"].as_u64().unwrap();
    d.post(&format!("/api/panes/{other}/send"), json!({ "text": "echo other-tab-secret", "enter": true }));
    let a = d.open("hello");
    d.wait(a, "idle");

    // It was given arugula: loopback /mcp with a token of its own, which
    // its log doesn't keep.
    let servers = std::fs::read_dir(&d.sessions)
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("mcp-"))
        .map(|e| serde_json::from_slice::<Value>(&std::fs::read(e.path()).unwrap()).unwrap())
        .expect("the session's MCP servers");
    let ours = servers.as_array().unwrap().iter().find(|s| s["name"] == "arugula").cloned().unwrap();
    assert_eq!(ours["type"], "http");
    assert_eq!(ours["url"], format!("http://127.0.0.1:{}/mcp", d.port));
    let auth = ours["headers"][0]["value"].as_str().unwrap().to_owned();
    assert!(auth.starts_with("Bearer ilb_"), "{auth}");
    let token = auth.trim_start_matches("Bearer ");
    let log = std::fs::read_dir(d.state.join(format!("blocks/{a}")))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("seg-"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect::<String>();
    assert!(log.contains("<redacted>") && !log.contains(token), "the token stays out of the log");

    // Its project's dev server, in a pane beside it... `python3 -m
    // http.server`'s, without its HTTPServer, which looks up 127.0.0.1's
    // name before it serves (35s on a Mac whose DNS doesn't answer that).
    let port = free_port();
    let serve = format!(
        "python3 -c 'import http.server as h, socketserver as s; \
         v = s.TCPServer((\"127.0.0.1\", {port}), h.SimpleHTTPRequestHandler); \
         print(\"Serving HTTP\", flush=True); v.serve_forever()'"
    );
    let r = agent_mcp(&d, a, "run", json!({ "command": serve, "cwd": d.sessions })).unwrap();
    let server = r["pane"].as_u64().unwrap();
    assert_eq!(tab_of(&d, server), tab_of(&d, a), "in its own tab");
    let m =
        agent_mcp(&d, a, "wait", json!({ "pane": server, "until": "match", "pattern": "Serving HTTP", "timeout": 30 }))
            .unwrap();
    assert_eq!(m["state"], "matched", "{m}");
    // ...and the page in a browser block beside itself.
    let b = agent_mcp(&d, a, "show", json!({ "kind": "port", "port": port })).unwrap()["block"].as_u64().unwrap();
    assert_eq!(tab_of(&d, b), tab_of(&d, a));
    let info = d.get(&format!("/api/blocks/{b}"))["info"].clone();
    assert_eq!((info["type"].as_str(), info["started_by"]["block"].as_u64()), (Some("browser"), Some(a)), "{info}");
    d.wait_for("the page to load", || d.state(b)["title"].as_str().is_some_and(|t| t.contains("Directory listing")));

    // It reads every tab, and `tab` narrows the list to one.
    let l = agent_mcp(&d, a, "list", json!({})).unwrap();
    let seen: Vec<u64> = l["panes"].as_array().unwrap().iter().map(|p| p["pane"].as_u64().unwrap()).collect();
    assert!(seen.contains(&a) && seen.contains(&server) && seen.contains(&b) && seen.contains(&other), "{l}");
    let one = agent_mcp(&d, a, "list", json!({ "tab": tab_of(&d, a).to_string() })).unwrap();
    let seen: Vec<u64> = one["panes"].as_array().unwrap().iter().map(|p| p["pane"].as_u64().unwrap()).collect();
    assert!(seen.contains(&a) && seen.contains(&server) && !seen.contains(&other), "{one}");
    // Touching another tab is refused.
    for (tool, args) in [
        ("send_input", json!({ "pane": other, "text": "rm -rf ~" })),
        ("read_output", json!({ "pane": other })),
        ("close", json!({ "pane": other })),
        ("run", json!({ "command": "true", "split": other })),
        ("run", json!({ "command": "true", "vm": true })),
        ("show", json!({ "kind": "port", "port": port, "beside": other })),
        ("show", json!({ "kind": "conversation", "id": "no-such-conversation", "beside": other })),
    ] {
        let e = agent_mcp(&d, a, tool, args.clone()).expect_err(&format!("{tool} {args}"));
        assert!(e.contains("own tab") || e.contains("another tab"), "{tool}: {e}");
    }
    let h = agent_mcp(&d, a, "history", json!({})).unwrap();
    assert!(!h.to_string().contains("other-tab-secret"), "{h}");
    // In its tab, it reads what it didn't start, but doesn't drive it.
    let e = agent_mcp(&d, a, "close", json!({ "pane": a })).unwrap_err();
    assert!(e.contains("wasn't started by this agent"), "{e}");
    agent_mcp(&d, a, "close", json!({ "pane": server })).unwrap();

    // Closed, its token goes with it.
    d.post(&format!("/api/panes/{a}/close"), json!({}));
    d.wait_for("the block to close", || d.raw("GET", &format!("/api/blocks/{a}"), None).0 == 404);
    assert_eq!(post_mcp(d.port, &auth), 401);
}

#[test]
fn one_agent_starts_another_and_answers_its_question() {
    let d = Daemon::child();
    let a = d.open("hello");
    d.wait(a, "idle");
    let b = agent_mcp(
        &d,
        a,
        "start_agent",
        json!({ "agent": "acp", "command": format!("python3 {}", fake()), "prompt": "ask one" }),
    )
    .unwrap()["block"]
        .as_u64()
        .unwrap();
    assert_eq!(tab_of(&d, b), tab_of(&d, a), "beside it");
    let w = agent_mcp(&d, a, "wait", json!({ "pane": b, "until": "needs_input", "timeout": 30 })).unwrap();
    assert_eq!(w["state"], "needs_input", "{w}");
    assert_eq!(w["ask"]["questions"][0]["question"], "Which colour do you prefer?", "{w}");
    agent_mcp(&d, a, "agent_respond", json!({ "pane": b, "action": "answer", "answers": { "question_0": "Blue" } }))
        .unwrap();
    let w = agent_mcp(&d, a, "wait", json!({ "pane": b, "until": "idle", "timeout": 30 })).unwrap();
    assert_ne!(w["state"], "needs_input", "{w}");
    let t = agent_mcp(&d, a, "read_output", json!({ "pane": b })).unwrap();
    assert!(t["text"].as_str().unwrap().contains("You answered: Which colour do you prefer? Blue"), "{t}");
    // Who answered is on record.
    let s = d.state(b);
    assert!(s.to_string().contains("mcp:fake-agent"), "{s}");

    // Arugula #2289: the agent that started it restarts it, on the same
    // conversation, on record as whoever did.
    let session = s["session_id"].clone();
    agent_mcp(&d, a, "agent_respond", json!({ "pane": b, "action": "restart" })).unwrap();
    d.wait_for("it to be back", || d.state(b)["status"] == "ready");
    let s = d.state(b);
    assert_eq!(s["session_id"], session, "{s}");
    let text = d.raw("GET", &format!("/api/panes/{b}/capture"), None).1;
    assert!(text.contains("Restarted the agent by mcp:fake-agent"), "{text}");
    let e = agent_mcp(&d, b, "agent_respond", json!({ "pane": a, "action": "restart" })).unwrap_err();
    assert!(e.contains("wasn't started by this agent"), "{e}");

    // #163: it hands out tools and a mode, but never every check off.
    let start = |mode: &str| {
        let args = json!({ "agent": "acp", "command": format!("python3 {}", fake()), "prompt": "mode",
            "allow": ["Bash"], "permission_mode": mode });
        agent_mcp(&d, a, "start_agent", args)
    };
    // Codex's own name for it too (Arugula #1584), not only Claude Code's.
    for mode in ["bypassPermissions", "full-access", "agent-full-access"] {
        let e = start(mode).unwrap_err();
        assert!(e.contains("only the user"), "{mode}: {e}");
    }
    let c = start("auto").unwrap()["block"].as_u64().unwrap();
    d.wait(c, "idle");
    let s = d.state(c);
    assert_eq!((s["allow"].clone(), s["permission_mode"].as_str()), (json!([{ "tool": "Bash" }]), Some("auto")));
    assert!(entries(&s).iter().any(|e| e["text"] == "Mode: auto"), "{s}");
}

/// An agent block that opens another leaves who it was on the new block
/// (Arugula #1507): its block, its session and the issue it named, which
/// `list` shows as `opened_by`; the old `started_by` string stays.
#[test]
fn a_block_says_which_session_opened_it() {
    let d = Daemon::child();
    let config = json!({ "agent": "acp", "command": ["python3", fake()], "cwd": d.sessions, "prompt": "hello",
        "session": "chief" });
    let a = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(a, "idle");
    let b = agent_mcp(
        &d,
        a,
        "start_agent",
        json!({ "agent": "acp", "command": format!("python3 {}", fake()), "prompt": "hello", "issue": "acme/widgets#5" }),
    )
    .unwrap()["block"]
        .as_u64()
        .unwrap();
    let by = d.get(&format!("/api/blocks/{b}"))["info"]["started_by"].clone();
    assert_eq!(
        (by["block"].as_u64(), by["session"].as_str(), by["issue"].as_str()),
        (Some(a), Some("chief"), Some("acme/widgets#5")),
        "{by}"
    );
    let l = agent_mcp(&d, a, "list", json!({})).unwrap();
    let e = l["panes"].as_array().unwrap().iter().find(|p| p["pane"] == b).unwrap();
    assert_eq!(e["started_by"], by["by"], "{e}");
    assert_eq!(e["opened_by"], json!({ "block": a, "session": "chief", "issue": "acme/widgets#5" }), "{e}");
    // `arugula ls --json` reads the same pane info.
    let ls = d.get("/api/panes");
    let info = ls.as_array().unwrap().iter().find(|p| p["id"] == b).unwrap();
    assert_eq!(info["started_by"]["session"], "chief", "{info}");
}

/// Closing an agent block closes the display blocks it opened, however it
/// is closed, and keeps the terminals and the agents it started
/// (Arugula #1743).
#[test]
fn closing_an_agent_block_closes_the_display_blocks_it_opened() {
    let d = Daemon::child();
    let file = d.sessions.join("opened.txt");
    std::fs::write(&file, "one\n").unwrap();
    let start = || {
        let config = json!({ "agent": "acp", "command": ["python3", fake()], "cwd": d.sessions, "prompt": "hello" });
        let a = d.open_with(json!({ "type": "agent", "config": config }));
        d.wait(a, "idle");
        a
    };
    let live = |id: u64| d.get("/api/panes").as_array().unwrap().iter().any(|p| p["id"] == id);
    let opens = |a: u64| {
        let show = |path: &std::path::Path| {
            agent_mcp(&d, a, "show", json!({ "kind": "file", "path": path })).unwrap()["block"].as_u64().unwrap()
        };
        let shown = (show(&file), show(&file));
        let shell = agent_mcp(&d, a, "run", json!({ "command": "sleep 300" })).unwrap()["pane"].as_u64().unwrap();
        let sub = agent_mcp(
            &d,
            a,
            "start_agent",
            json!({ "agent": "acp", "command": format!("python3 {}", fake()), "prompt": "hello" }),
        )
        .unwrap()["block"]
            .as_u64()
            .unwrap();
        d.wait(sub, "idle");
        // What the sub-agent itself opened is its own, and goes with the first.
        let deep =
            agent_mcp(&d, sub, "show", json!({ "kind": "file", "path": &file })).unwrap()["block"].as_u64().unwrap();
        (shown, shell, sub, deep)
    };

    // The close tool says how many went with it.
    let a = start();
    let (shown, shell, sub, deep) = opens(a);
    let other = start();
    let theirs =
        agent_mcp(&d, other, "show", json!({ "kind": "file", "path": &file })).unwrap()["block"].as_u64().unwrap();
    let closed = Mcp::bridge(&d, None).call("close", json!({ "pane": a })).unwrap();
    let closed = closed["summary"].as_str().unwrap().to_owned();
    assert!(closed.contains(&format!("Closed %{a}")) && closed.contains(", and the 3 blocks it opened"), "{closed}");
    assert!(!live(a) && !live(shown.0) && !live(shown.1) && !live(deep), "its display blocks closed");
    assert!(live(shell) && live(sub), "a terminal and an agent it started stay");
    assert!(live(theirs), "another agent's block stays");

    // `arugula close` over HTTP does the same.
    let b = start();
    let (shown, shell, ..) = opens(b);
    d.post(&format!("/api/panes/{b}/close"), json!({}));
    assert!(!live(b) && !live(shown.0) && !live(shown.1));
    assert!(live(shell));
}

/// M71: an agent attaches a file of its own: to an agent it started, as
/// that agent's prompt with an image in it; into a shell it started, its
/// path pasted; not into a program that wouldn't read a path, nor into
/// what it didn't start.
#[test]
fn an_agent_attaches_a_screenshot_to_a_pane() {
    let tmp = std::env::temp_dir().join(format!("ilg-attach-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let d = Daemon::child_env(&[], &[("TMPDIR", tmp.to_str().unwrap())]);
    let a = d.open("hello");
    d.wait(a, "idle");

    // To an agent it started, as base64.
    let command = format!("python3 {} --images", fake());
    let b = agent_mcp(&d, a, "start_agent", json!({ "agent": "acp", "command": command, "prompt": "hello" })).unwrap()
        ["block"]
        .as_u64()
        .unwrap();
    d.wait(b, "idle");
    agent_mcp(&d, a, "attach", json!({ "pane": b, "data": PNG_B64, "text": "look" })).unwrap();
    d.wait(b, "idle");
    let said = entries(&d.state(b)).into_iter().rev().find(|e| e["type"] == "agent").unwrap();
    assert_eq!(said["text"], "Saw 1 image(s) ['image/png']; text []");

    // Into a shell it started, by its path here.
    let shot = d.sessions.join("shot.png");
    std::fs::write(&shot, png()).unwrap();
    let sh = agent_mcp(&d, a, "run", json!({ "command": "true", "wait": true })).unwrap()["pane"].as_u64().unwrap();
    let r = agent_mcp(&d, a, "attach", json!({ "pane": sh, "path": shot })).unwrap();
    let pasted = r["path"].as_str().unwrap().to_owned();
    assert!(pasted.ends_with(".png") && pasted.contains("arugula-uploads"), "{r}");
    assert_eq!(std::fs::read(&pasted).unwrap(), png());
    d.wait_for("the path on its screen", || {
        let screen = agent_mcp(&d, a, "read_output", json!({ "pane": sh, "screen": true })).unwrap();
        screen["text"].as_str().unwrap_or("").replace('\n', "").contains(&pasted)
    });

    // Not into what wouldn't read a path, nor what it didn't start.
    let busy = agent_mcp(&d, a, "run", json!({ "command": "sleep 60" })).unwrap()["pane"].as_u64().unwrap();
    d.wait_for("sleep in front", || {
        agent_mcp(&d, a, "attach", json!({ "pane": busy, "path": shot })).is_err_and(|e| e.contains("sleep"))
    });
    let e = agent_mcp(&d, a, "attach", json!({ "pane": a, "data": PNG_B64 })).unwrap_err();
    assert!(e.contains("wasn't started by this agent"), "{e}");
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_failed_here_yesterday() {
    let d = Daemon::child();
    let s = bridge(&d, Client::named("claude-code")).await;
    let repo = d.sessions.join("repo");
    let elsewhere = d.sessions.join("elsewhere");
    for dir in [&repo, &elsewhere] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let mut yesterday = vec![];
    for (cmd, dir) in [("cargo-test-m16 || false", &repo), ("true", &repo), ("false", &elsewhere)] {
        yesterday
            .push(call(&s, "run", json!({ "command": cmd, "cwd": dir, "wait": true })).await["pane"].as_u64().unwrap());
    }
    // ...made yesterday's: their history, a day and a bit back.
    let re = regex::Regex::new(r#""at_ms":(\d+)"#).unwrap();
    for p in &yesterday {
        let index = d.state.join(format!("blocks/{p}/index"));
        let text = std::fs::read_to_string(&index).unwrap();
        let shifted = re.replace_all(&text, |c: &regex::Captures| {
            format!("\"at_ms\":{}", c[1].parse::<u64>().unwrap() - 30 * 3600 * 1000)
        });
        std::fs::write(&index, shifted.as_bytes()).unwrap();
    }
    // And one today.
    call(&s, "run", json!({ "command": "false # today", "cwd": repo, "wait": true })).await;

    let h = call(&s, "history", json!({ "failed": true, "cwd": repo, "since": "2d", "before": "1d" })).await;
    let cmds: Vec<&str> = h["commands"].as_array().unwrap().iter().map(|c| c["command"].as_str().unwrap()).collect();
    assert_eq!(cmds, ["cargo-test-m16 || false"], "{h}");
    assert!(h["summary"].as_str().unwrap().starts_with("1 failed command"), "{h}");
    s.cancel().await.unwrap();
}

/// #147: prompt_agent, one call per turn, no sleeps here: Claude Code
/// (recorded, replayed) in a terminal pane, and an agent block.
#[tokio::test(flavor = "multi_thread")]
async fn prompt_agent_waits_for_the_turn() {
    let d = Daemon::child();
    let s = bridge(&d, Client::named("claude-code")).await;
    let scratch = Scratch::new("mcp-prompt");
    let r = replay::Replay::install(&scratch.join("bin"), "claude", "claude_turn");
    d.post("/api/panes/1/send", json!({"text": r.path(), "enter": true}));
    let wait = |line: &'static str, n: usize| {
        let r = &r;
        tokio::task::block_in_place(move || r.reached(line, n))
    };
    wait("m blocked", 1);
    d.post("/api/panes/1/keys", json!({"keys": ["Down", "Enter"]}));
    wait("m idle", 1);
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while d.get("/api/panes/1/detection")["shown"] != "idle" {
        let why = (d.get("/api/panes/1/detection"), d.get("/api/panes/1/capture"), r.log());
        assert!(std::time::Instant::now() < deadline, "its screen isn't read as idle: {why:?}");
        std::thread::sleep(Duration::from_millis(50));
    }

    let v = call(
        &s,
        "prompt_agent",
        json!({ "pane": 1, "text": "Run this shell command: sleep 4 && touch made-by-claude.txt" }),
    )
    .await;
    assert_eq!(v["result"], "needs_input", "{v}");
    assert_eq!(v["question"], "Claude Code asks to run `sleep 4 && touch made-by-claude.txt`", "{v}");
    // Waiting on that: nothing typed, the question back.
    let v = call(&s, "prompt_agent", json!({ "pane": 1, "text": "never mind" })).await;
    assert_eq!(v["result"], "blocked", "{v}");
    assert!(v["summary"].as_str().unwrap().contains("nothing was typed"), "{v}");
    // Answered (Enter), and through to the end of the turn.
    let v = call(&s, "prompt_agent", json!({ "pane": 1, "text": "", "answering": true })).await;
    assert_eq!(v["result"], "done", "{v}");
    let screen = d.get("/api/panes/1/capture").as_str().unwrap_or_default().to_owned();
    assert!(screen.contains("has been created") && screen.contains("? for shortcuts"), "{screen}");

    // An agent block: its question comes back with the call.
    let b = d.open("hello");
    d.wait(b, "idle");
    let v = call(&s, "prompt_agent", json!({ "pane": b, "text": "ask one" })).await;
    assert_eq!(v["result"], "needs_input", "{v}");
    assert_eq!(v["ask"]["questions"][0]["question"], "Which colour do you prefer?", "{v}");
    let v = call(&s, "prompt_agent", json!({ "pane": b, "text": "recall" })).await;
    assert_eq!(v["result"], "blocked", "{v}");
}

/// #576: who a prompt_agent turn is recorded as: the MCP client, never the
/// owner.
#[tokio::test(flavor = "multi_thread")]
async fn prompt_agent_records_the_client_as_who_prompted() {
    let d = Daemon::child();
    let s = bridge(&d, Client::named("claude-code")).await;
    let b = d.open("hello");
    d.wait(b, "idle");
    let v = call(&s, "prompt_agent", json!({ "pane": b, "text": "recall" })).await;
    assert_eq!(v["result"], "done", "{v}");
    // The block notes who the turn is from, just before it.
    let entries = d.state(b)["entries"].clone();
    let at = entries.as_array().unwrap().iter().position(|e| e["text"] == "recall").unwrap();
    assert_eq!(entries[at - 1]["text"], "A follow-up from mcp:claude-code", "{entries}");
}

/// AR-1 (#1475): a turn that edits one file and commits another comes back
/// with its final message, clean, and the work it left: the edit uncommitted,
/// the one commit and its diffstat. Both prompt_agent and wait (idle) say so.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_returns_its_message_and_the_work_it_left() {
    let d = Daemon::child();
    let s = bridge(&d, Client::named("claude-code")).await;
    let scratch = Scratch::new("mcp-turn-result");
    let repo = scratch.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git").args(args).current_dir(&repo).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.email", "t@example.com"]);
    git(&["config", "user.name", "T"]);
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    git(&["add", "a.txt"]);
    git(&["commit", "-q", "-m", "start"]);
    // The reflog counts seconds: the turn starts in a later one than this.
    tokio::time::sleep(Duration::from_millis(1100)).await;

    let config = json!({ "agent": "acp", "command": ["python3", fake()], "cwd": repo, "prompt": "hello" });
    let b = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(b, "idle");

    let v = call(&s, "prompt_agent", json!({ "pane": b, "text": "work a.txt b.txt" })).await;
    assert_eq!(v["result"], "done", "{v}");
    let turn = &v["turn"];
    assert_eq!(turn["message"], "done", "{v}");
    let work = &turn["work"];
    assert_eq!(work["branch"], "main", "{v}");
    assert_eq!(work["pushed"], false, "{v}");
    assert_eq!(work["uncommitted"], json!(["a.txt"]), "{v}");
    let commits = work["commits"].as_array().unwrap_or_else(|| panic!("no commits: {v}"));
    assert_eq!(commits.len(), 1, "{v}");
    assert!(commits[0].as_str().unwrap().ends_with(" add b.txt"), "{v}");
    assert!(work["diffstat"].as_str().unwrap().contains("b.txt"), "{v}");
    assert!(!work["diffstat"].as_str().unwrap().contains("a.txt"), "{v}");
    assert_eq!(work["head"], git(&["rev-parse", "--short", "HEAD"]), "{v}");
    let summary = v["summary"].as_str().unwrap();
    assert!(summary.contains("UNCOMMITTED: 1 file") && summary.contains("\"done\""), "{summary}");

    // wait (idle) says the same, once the turn is done.
    let w = call(&s, "wait", json!({ "pane": b, "until": "idle" })).await;
    assert_eq!(w["turn"], *turn, "{w}");
    assert!(w["summary"].as_str().unwrap().contains("UNCOMMITTED"), "{w}");

    // A directory that isn't a repo: the message alone.
    let plain = scratch.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let config = json!({ "agent": "acp", "command": ["python3", fake()], "cwd": plain, "prompt": "hello" });
    let p = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait(p, "idle");
    let v = call(&s, "prompt_agent", json!({ "pane": p, "text": "recall" })).await;
    assert_eq!(v["result"], "done", "{v}");
    assert!(v["turn"]["message"].is_string() && v["turn"].get("work").is_none(), "{v}");
}

/// The `labs` file in the state dir lists `delegate`, `doc` and the other
/// jobs (kinds of show and list), and removing it takes them away again,
/// with no restart. Each is read where it's used, on a `stat`. Chat's old
/// pane-thread text never comes back (#1095); M198's thread tools are
/// listed without labs.
#[tokio::test(flavor = "multi_thread")]
async fn labs_lists_all_the_tools() {
    let d = Daemon::child();
    let s = bridge(&d, Client::named("claude-code")).await;
    let names = |tools: &[rmcp::model::Tool]| tools.iter().map(|t| t.name.to_string()).collect::<Vec<_>>();
    let instructions = |s: &Session| s.peer_info().and_then(|i| i.instructions.clone()).unwrap_or_default();
    assert_eq!(s.list_all_tools().await.unwrap().len(), 49 - NO_FORGE);
    assert!(!instructions(&s).contains("read_thread"), "{}", instructions(&s));
    // A daemon that hasn't joined Arugula cloud says Docs, not issues or
    // boards (Arugula #1403).
    let said = instructions(&s);
    assert!(said.contains(arugula_proto::flags::DOCS_STEERING), "{said}");
    assert!(!said.contains(arugula_proto::flags::ISSUES_STEERING), "{said}");
    assert!(!said.contains(arugula_proto::flags::BOARDS_STEERING), "{said}");

    // With Labs built in, the `labs` file lists them.
    #[cfg(feature = "labs")]
    {
        arugula_testkit::labs(&d.state, true);
        let with = s.list_all_tools().await.unwrap();
        assert_eq!(with.len(), 50, "{:?}", names(&with));
        assert!(with.iter().any(|t| t.name == "delegate"), "delegate isn't listed with labs");
        for (tool, kind) in [("show", "app"), ("show", "workspace")] {
            assert!(kinds(&with, tool).contains(&kind.to_owned()), "{tool} kind {kind} isn't listed with labs");
        }
        for (tool, kind) in [("show", "managoat"), ("list", "managoat_agents"), ("list", "managoat_agent")] {
            assert!(!kinds(&with, tool).contains(&kind.to_owned()), "retired {tool} kind {kind} is listed with labs");
        }
        // A new connection's instructions have no thread-reading text.
        let s2 = bridge(&d, Client::named("claude-code")).await;
        assert!(!instructions(&s2).contains("read_thread"), "{}", instructions(&s2));
        s2.cancel().await.unwrap();

        arugula_testkit::labs(&d.state, false);
        // A `fountain` flag from before #942's F5 changes nothing.
        std::fs::write(d.state.join("flags.json"), r#"{"flags":{"fountain":false}}"#).unwrap();
        let without = s.list_all_tools().await.unwrap();
        assert_eq!(without.len(), 49 - NO_FORGE);
        assert!(!kinds(&without, "show").contains(&"managoat".to_owned()));
        assert!(!kinds(&without, "show").contains(&"workspace".to_owned()));
    }
    // Without it, the file changes nothing: they aren't in this build.
    #[cfg(not(feature = "labs"))]
    {
        arugula_testkit::labs(&d.state, true);
        let with = s.list_all_tools().await.unwrap();
        assert_eq!(with.len(), 49 - NO_FORGE, "{:?}", names(&with));
        assert!(!kinds(&with, "show").contains(&"managoat".to_owned()));
        assert!(!instructions(&s).contains("read_thread"), "{}", instructions(&s));
        arugula_testkit::labs(&d.state, false);
    }
    s.cancel().await.unwrap();
}

/// #370: a Labs flag turned on after a session started reaches it with no
/// restart. The daemon says it declares `listChanged`, tells the open
/// session once (the bridge carries it), `capabilities` says the tool is
/// allowed but not in the list the session has until it lists again, and
/// then says nothing of it.
#[cfg(feature = "labs")]
#[tokio::test(flavor = "multi_thread")]
async fn a_flag_turned_on_later_reaches_the_open_session() {
    let d = Daemon::child();
    let client = Client::named("claude-code");
    let s = bridge(&d, client.clone()).await;
    let declared = s.peer_info().and_then(|i| i.capabilities.tools.as_ref().and_then(|t| t.list_changed));
    assert_eq!(declared, Some(true), "the server declares tools.listChanged");
    let caps = call(&s, "capabilities", json!({})).await;
    assert!(caps.get("tool_status").is_none(), "everything is loaded at first: {caps}");
    let has = |tools: &[rmcp::model::Tool], name: &str| tools.iter().any(|t| t.name == name);
    assert!(!has(&s.list_all_tools().await.unwrap(), "delegate"));
    assert_eq!(client.list_changed.load(Ordering::Relaxed), 0);

    arugula_testkit::labs(&d.state, true);
    let waited = std::time::Instant::now();
    while client.list_changed.load(Ordering::Relaxed) == 0 {
        assert!(waited.elapsed() < Duration::from_secs(20), "the session was never told the list changed");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let caps = call(&s, "capabilities", json!({})).await;
    let status = caps["tool_status"].as_array().expect("tool_status").iter().find(|t| t["tool"] == "delegate");
    let status = status.unwrap_or_else(|| panic!("delegate isn't said to be missing: {caps}"));
    assert_eq!(status["status"], "reconnect", "{status}");
    assert!(status["note"].as_str().unwrap().contains("will pick it up"), "{status}");

    assert!(has(&s.list_all_tools().await.unwrap(), "delegate"), "the next tools/list has delegate");
    let caps = call(&s, "capabilities", json!({})).await;
    assert!(caps.get("tool_status").is_none(), "listed again, so loaded: {caps}");
    // Read again with the same flags, it is not told twice.
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(client.list_changed.load(Ordering::Relaxed), 1, "one change, one notification");
    s.cancel().await.unwrap();
}

/// A Claude Code in a terminal pane, through `arugula mcp`, is that pane
/// where a call leaves one out, and `list` says which it is.
#[cfg(feature = "labs")]
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_pane_is_the_default_of_the_mcp_server_it_runs() {
    let d = Daemon::child();
    arugula_testkit::labs(&d.state, true);
    let mine = d.get("/api/panes")[0]["id"].as_u64().unwrap();
    let other = d.post("/api/run", json!({}))["pane"].as_u64().unwrap();

    let s = bridge_in(&d, Client::named("claude-code"), Some(mine)).await;
    // Splitting "self" opens beside it, in its tab.
    let r = call(&s, "run", json!({ "split": "self" })).await;
    let split = r["pane"].as_u64().unwrap();
    assert_ne!(split, mine);
    let tab = |p: u64| d.get("/api/panes").as_array().unwrap().iter().find(|x| x["id"] == p).unwrap()["tab"].clone();
    assert_eq!(tab(split), tab(mine), "{r}");
    // It records the terminal that started it, for the Overview to name (Arugula #1441), and no block that may drive it.
    let info = d.get("/api/panes").as_array().unwrap().iter().find(|x| x["id"] == split).cloned().unwrap();
    assert_eq!((info["started_by"]["from"].as_u64(), info["started_by"].get("block")), (Some(mine), None), "{info}");
    let l = call(&s, "list", json!({})).await;
    let you: Vec<u64> = l["panes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["you"] == true)
        .map(|p| p["pane"].as_u64().unwrap())
        .collect();
    assert_eq!(you, [mine], "only the caller's row says you: {l}");
    assert!(l["panes"].as_array().unwrap().iter().any(|p| p["pane"] == other), "{l}");
    assert!(l["panes"].as_array().unwrap().iter().all(|p| p.get("you").is_none() || p["you"] == true), "{l}");
    s.cancel().await.unwrap();

    // No pane, as before.
    let s = bridge_in(&d, Client::named("claude-code"), None).await;
    assert!(refused(&s, "run", json!({ "split": "Self" })).await.contains("no pane of its own"));
    let l = call(&s, "list", json!({})).await;
    assert!(l["panes"].as_array().unwrap().iter().all(|p| p.get("you").is_none()), "{l}");
    s.cancel().await.unwrap();

    // A pane that isn't open resolves no better than a wrong one named.
    let s = bridge_in(&d, Client::named("claude-code"), Some(9999)).await;
    let by_default = refused(&s, "read_file", json!({ "path": "notes.txt" })).await;
    assert_eq!(by_default, refused(&s, "read_file", json!({ "path": "notes.txt", "pane": 9999 })).await);
    s.cancel().await.unwrap();
}

/// The header only fills in a default: an agent block's token is its own
/// pane, whatever pane the request says it is in.
#[cfg(feature = "labs")]
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_blocks_token_is_its_own_pane_whatever_the_header_says() {
    use axum::http::{HeaderName, HeaderValue};
    let d = Daemon::child_with(&["--block-listen", "127.0.0.1:0"]);
    arugula_testkit::labs(&d.state, true);
    let other = d.post("/api/run", json!({}))["pane"].as_u64().unwrap();
    let a = d.open("hello");
    d.wait(a, "idle");
    let servers = std::fs::read_dir(&d.sessions)
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("mcp-"))
        .map(|e| serde_json::from_slice::<Value>(&std::fs::read(e.path()).unwrap()).unwrap())
        .expect("the session's MCP servers");
    let ours = servers.as_array().unwrap().iter().find(|s| s["name"] == "arugula").cloned().unwrap();
    let token = ours["headers"][0]["value"].as_str().unwrap().trim_start_matches("Bearer ").to_owned();

    let mut config =
        StreamableHttpClientTransportConfig::with_uri(format!("http://127.0.0.1:{}/mcp", d.port)).auth_header(token);
    config
        .custom_headers
        .insert(HeaderName::from_static("x-arugula-pane"), HeaderValue::from_str(&other.to_string()).unwrap());
    let s = Client::named("claude-code").serve(StreamableHttpClientTransport::from_config(config)).await.unwrap();
    let l = call(&s, "list", json!({})).await;
    let you: Vec<u64> = l["panes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["you"] == true)
        .map(|p| p["pane"].as_u64().unwrap())
        .collect();
    assert_eq!(you, [a], "{l}");
    s.cancel().await.unwrap();
}

// ---------------------------------------------------------------- #234

const OWNER: &str = "me@example.com";
const FRIEND: &str = "friend@example.com";

/// A daemon on a tailnet (so tests can be someone else), its first pane
/// and session, and FRIEND an editor there.
fn shared_daemon(env: &[(&str, &str)]) -> (Daemon, u64, u64) {
    let args = ["--owner", OWNER, "--tailscale-socket", "/nonexistent/sock"];
    let d = Daemon::child_env(&args, env);
    let p = &d.get("/api/panes")[0];
    let (pane, session) = (p["id"].as_u64().unwrap(), p["session"].as_u64().unwrap());
    d.post("/api/acl", json!({ "session": session, "principal": format!("tailnet:{FRIEND}"), "role": "editor" }));
    (d, pane, session)
}

/// A POST on the socket as the CLI sends it under Claude Code: the HTTP
/// status. Like the CLI, it sends no body to a route that takes none
/// (`Request::without_body`, as close's): the daemon answers those without
/// reading one, and hangs up on a body it left unread, so the write or the
/// read here would fail with a broken pipe or a reset (#910). The request
/// goes in one write, as the CLI's does.
fn as_agent(d: &Daemon, path: &str, body: Option<Value>) -> u16 {
    use std::io::{Read, Write};
    let mut s = std::os::unix::net::UnixStream::connect(d.sock()).unwrap();
    let body = body.map(|b| b.to_string()).unwrap_or_default();
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/json\r\nX-Arugula-Agent: 1\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out.split_whitespace().nth(1).unwrap().parse().unwrap()
}

fn invite_blocks(d: &Daemon) -> Vec<u64> {
    let panes = d.get("/api/panes");
    panes.as_array().unwrap().iter().filter(|p| p["type"] == "invite").map(|p| p["id"].as_u64().unwrap()).collect()
}

fn grant_of(d: &Daemon, principal: &str) -> Option<Value> {
    d.get("/api/acl")["grants"].as_array().unwrap().iter().find(|g| g["principal"] == principal).cloned()
}

/// The card on a block (or pane), if one is open.
fn card_on(d: &Daemon, id: u64) -> Value {
    let panes = d.get("/api/panes");
    panes.as_array().unwrap().iter().find(|p| p["id"] == id).map(|p| p["ask"].clone()).unwrap_or(Value::Null)
}

/// `read_invite` until it isn't waiting.
fn settled(m: &Mcp, draft: &str, pane: Option<u64>) -> Value {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let r = m.call("read_invite", json!({ "draft": draft, "pane": pane })).unwrap();
        if r["status"] != "waiting" {
            return r;
        }
        assert!(std::time::Instant::now() < deadline, "still waiting: {r}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn an_invite_waits_for_the_owner_and_only_they_send_it() {
    let (d, pane, _) = shared_daemon(&[]);
    // A full client outside any pane (no $ARUGULA_PANE).
    let m = Mcp::bridge(&d, None);
    let note = "the flaky test needs their eyes";

    // Where is unsaid; whom nobody knows; never an owner: no card.
    let e = m.call("invite_person", json!({ "who": "tailnet:sam@example.com", "note": note })).unwrap_err();
    assert!(e.contains("pane:"), "{e}");
    let e = m.call("invite_person", json!({ "who": "sam", "pane": pane, "note": note })).unwrap_err();
    assert!(e.contains("share once from the web"), "{e}");
    let e = m.call("invite_person", json!({ "who": FRIEND, "pane": pane, "role": "owner", "note": note })).unwrap_err();
    assert!(e.contains("never makes an owner"), "{e}");
    let e = m.call("invite_person", json!({ "who": FRIEND, "pane": pane, "note": " " })).unwrap_err();
    assert!(e.contains("note"), "{e}");
    assert!(invite_blocks(&d).is_empty(), "no card for any of that");

    // A draft, at once; nothing shared.
    let sam = "tailnet:sam@example.com";
    let r = m.call("invite_person", json!({ "who": sam, "pane": pane, "role": "editor", "note": note })).unwrap();
    assert_eq!(r["status"], "waiting", "{r}");
    let draft = r["draft"].as_str().unwrap().to_owned();
    let block = r["block"].as_u64().unwrap();
    assert!(grant_of(&d, sam).is_none());
    assert_eq!(tab_of(&d, block), tab_of(&d, pane), "beside the pane");
    // The card goes up after invite_person answers (`draft` raises it on
    // its own task): read or answered before then, it isn't there.
    d.wait_for("its card", || card_on(&d, block)["id"] == draft.as_str());
    let card = card_on(&d, block);
    assert_eq!(card["source"], "invite", "{card}");
    let name = d.get("/api/panes")[0]["session_name"].as_str().unwrap().to_owned();
    assert_eq!(
        card["message"],
        format!(
            "claude-code (pane %{pane}) wants to bring sam@example.com (editor) into {name} at pane %{pane}: {note}"
        )
    );
    assert!(card_on(&d, pane).is_null(), "never on the pane itself");
    assert_eq!(m.call("read_invite", json!({ "draft": draft, "pane": pane })).unwrap()["status"], "waiting");

    // An editor may answer other cards, not this one: by the card, or the
    // push's action. Nor an agent, through agent_respond.
    let body = json!({ "id": draft, "content": { "role": "editor" } });
    let (status, text) = d.raw_as(FRIEND, "POST", &format!("/api/blocks/{block}/call/answer"), Some(body));
    assert_eq!(status, 403, "{text}");
    let act = json!({ "action": "answer", "pane": block, "content": { "role": "editor" } });
    let (status, text) = d.raw_as(FRIEND, "POST", "/api/attention/act", Some(act));
    assert_eq!(status, 403, "{text}");
    let (status, _) = d.raw_as(FRIEND, "POST", "/api/attention/act", Some(json!({ "action": "deny", "pane": block })));
    assert_eq!(status, 403);
    let e = m.call("agent_respond", json!({ "pane": block, "action": "answer", "answers": {} })).unwrap_err();
    assert!(e.contains("only the session's owner"), "{e}");
    // Nor Claude Code on the owner's own CLI (it says so).
    assert_eq!(as_agent(&d, &format!("/api/blocks/{block}/call/answer"), Some(json!({ "content": {} }))), 403);
    assert_eq!(
        as_agent(&d, "/api/attention/act", Some(json!({ "action": "answer", "pane": block, "content": {} }))),
        403
    );
    // Nor may it skip the card: invite on the CLI, or make a card of its
    // own (whose words needn't be what it does), or pin a team.
    let session = d.get("/api/panes")[0]["session"].clone();
    let direct = json!({ "session": session, "who": sam, "role": "editor", "drive_minutes": 60 });
    assert_eq!(as_agent(&d, "/api/invite", Some(direct)), 403);
    assert_eq!(as_agent(&d, "/api/team-pins", Some(json!({ "pins": {} }))), 403);
    let forged = json!({ "type": "invite", "config": { "drafter": "%1", "drafts": [] } });
    let (status, text) = d.raw("POST", "/api/blocks", Some(forged));
    assert_eq!(status, 403, "{text}");
    assert_eq!(invite_blocks(&d), [block], "no other invite block");
    assert!(grant_of(&d, sam).is_none(), "nothing granted");
    assert_eq!(card_on(&d, block)["id"], draft.as_str(), "the card waits still");

    // The owner sends it: #233's invite, as them.
    let content = json!({ "role": "editor", "note": "edited: the flaky test" });
    let (status, text) =
        d.raw("POST", &format!("/api/blocks/{block}/call/answer"), Some(json!({ "content": content })));
    assert_eq!(status, 200, "{text}");
    let r = settled(&m, &draft, Some(pane));
    assert_eq!(r["status"], "sent", "{r}");
    assert_eq!((r["delivery"].as_str(), r["grant"]["principal"].as_str()), (Some("unreachable"), Some(sam)), "{r}");
    assert!(r["delivery_reason"].is_string() && r["settled_by"].is_string(), "{r}");
    assert_eq!(r["note"], "edited: the flaky test");
    assert_eq!(grant_of(&d, sam).unwrap()["role"], "editor");
    let audit = d.get("/api/acl")["audit"].clone();
    let line = audit.as_array().unwrap().iter().find(|a| a["action"] == "invite").cloned().unwrap();
    assert_eq!(
        (line["by"].as_str(), line["approved_by"].as_str(), line["drafted_by"].as_str(), line["drafted_in"].as_u64()),
        (Some("owner"), r["settled_by"].as_str(), Some("mcp:claude-code"), Some(pane)),
        "{line}"
    );

    // Declined, with a reason the agent reads; and without one.
    let kim = "tailnet:kim@example.com";
    let r = m.call("invite_person", json!({ "who": kim, "pane": pane, "note": note })).unwrap();
    let draft = r["draft"].as_str().unwrap().to_owned();
    assert_eq!(r["block"].as_u64(), Some(block), "the same block for the same caller");
    d.wait_for("its card", || card_on(&d, block)["id"] == draft.as_str());
    let content = json!({ "decline": true, "reason": "not this week" });
    d.post(&format!("/api/blocks/{block}/call/answer"), json!({ "content": content }));
    let r = settled(&m, &draft, Some(pane));
    assert_eq!((r["status"].as_str(), r["reason"].as_str()), (Some("declined"), Some("not this week")), "{r}");
    assert!(r["summary"].as_str().unwrap().contains("not this week"));
    let r = m.call("invite_person", json!({ "who": kim, "pane": pane, "note": note })).unwrap();
    let draft = r["draft"].as_str().unwrap().to_owned();
    d.wait_for("its card", || card_on(&d, block)["id"] == draft.as_str());
    d.post(&format!("/api/blocks/{block}/call/decline"), json!({}));
    let r = settled(&m, &draft, Some(pane));
    assert_eq!((r["status"].as_str(), r["reason"].as_str()), (Some("declined"), None), "{r}");
    assert!(grant_of(&d, kim).is_none());

    // Five may wait; the sixth is refused.
    for _ in 0..5 {
        m.call("invite_person", json!({ "who": kim, "pane": pane, "note": note })).unwrap();
    }
    let e = m.call("invite_person", json!({ "who": kim, "pane": pane, "note": note })).unwrap_err();
    assert!(e.contains("wait for the user already"), "{e}");
    // Another caller reads none of them.
    let other = Mcp::bridge(&d, Some(block));
    let e = other.call("read_invite", json!({ "draft": draft })).unwrap_err();
    assert!(e.contains("no invite"), "{e}");
}

#[test]
fn an_unanswered_invite_is_dropped() {
    let (d, pane, _) = shared_daemon(&[("ARUGULA_INVITE_TTL_MS", "1500")]);
    let m = Mcp::bridge(&d, Some(pane));
    let r = m.call("invite_person", json!({ "who": "tailnet:sam@example.com", "note": "x" })).unwrap();
    assert_eq!(r["pane"].as_u64(), Some(pane), "the pane arugula mcp runs in, by default");
    let block = r["block"].as_u64().unwrap();
    let r = settled(&m, r["draft"].as_str().unwrap(), None);
    assert_eq!(r["status"], "dropped", "{r}");
    assert!(card_on(&d, block).is_null(), "its card went with it");
    assert!(grant_of(&d, "tailnet:sam@example.com").is_none());
}

#[test]
fn an_invite_card_leaves_the_panes_own_cards_alone() {
    let d = Daemon::child();
    let pane = d.get("/api/panes")[0]["id"].as_u64().unwrap();
    // Claude Code in that terminal, asking a question through its hook.
    let question = json!({ "questions": [{ "question": "Which colour?", "header": "Colour",
        "options": [{ "label": "Blue" }, { "label": "Red" }], "multiSelect": false }] });
    std::thread::scope(|s| {
        let asked = s.spawn(|| d.raw("POST", &format!("/api/panes/{pane}/ask"), Some(question)));
        d.wait_for("its question", || card_on(&d, pane)["kind"] == "questions");
        let q = card_on(&d, pane)["id"].clone();
        let m = Mcp::bridge(&d, Some(pane));
        let r = m.call("invite_person", json!({ "who": "tailnet:sam@example.com", "note": "x" })).unwrap();
        let block = r["block"].as_u64().unwrap();
        // Its card goes up on its own task: decline it once it's there.
        d.wait_for("the invite card", || card_on(&d, block)["id"] == r["draft"]);
        assert_eq!(card_on(&d, pane)["id"], q, "its own card stays");
        // Settling the invite doesn't answer it...
        d.post(&format!("/api/blocks/{block}/call/decline"), json!({}));
        settled(&m, r["draft"].as_str().unwrap(), None);
        assert_eq!(card_on(&d, pane)["id"], q);
        // ...nor answering it the invite.
        let r = m.call("invite_person", json!({ "who": "tailnet:sam@example.com", "note": "y" })).unwrap();
        let draft = r["draft"].as_str().unwrap().to_owned();
        d.wait_for("the invite card", || card_on(&d, block)["id"] == draft.as_str());
        let r = d.post(
            "/api/attention/act",
            json!({ "action": "answer", "pane": pane, "content": { "question_0": "Blue" } }),
        );
        assert_eq!(r["results"][0]["ok"], true, "{r}");
        let (status, text) = asked.join().unwrap();
        assert_eq!(status, 200, "{text}");
        assert!(text.contains("Blue"), "{text}");
        assert_eq!(card_on(&d, block)["id"], draft.as_str(), "the invite still waits");

        // A permission card, the same.
        let permit = json!({ "tool_name": "Bash", "tool_input": { "command": "ls" }, "session_id": "s" });
        let permitted = s.spawn(|| d.raw("POST", &format!("/api/panes/{pane}/permit"), Some(permit)));
        d.wait_for("its permission card", || card_on(&d, pane)["kind"] == "permission");
        assert_eq!(card_on(&d, block)["id"], draft.as_str());
        d.post(&format!("/api/blocks/{block}/call/answer"), json!({ "content": {} }));
        assert_eq!(settled(&m, &draft, None)["status"], "sent");
        assert_eq!(card_on(&d, pane)["kind"], "permission", "sending the invite left it");
        d.post("/api/attention/act", json!({ "action": "allow", "pane": pane }));
        let (status, text) = permitted.join().unwrap();
        assert_eq!(status, 200, "{text}");
        assert!(text.contains("allow"), "{text}");
        // Nothing raises anything on the invite block but itself (a card
        // that got there would wait for an answer: give it a few seconds).
        let mut c = std::os::unix::net::UnixStream::connect(d.sock()).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let body = json!({ "questions": [{ "question": "?" }] }).to_string();
        use std::io::{Read, Write};
        write!(
            c,
            "POST /api/panes/{block}/ask HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut head = [0u8; 12];
        c.read_exact(&mut head).expect("a question went up on the invite block");
        assert_eq!(&head[9..12], b"403");
    });
}

#[test]
fn an_agent_block_drafts_beside_itself() {
    let d = Daemon::child();
    let a = d.open("hello");
    d.wait(a, "idle");
    let r =
        agent_mcp(&d, a, "invite_person", json!({ "who": "tailnet:sam@example.com", "note": "pair on it" })).unwrap();
    assert_eq!((r["status"].as_str(), r["pane"].as_u64()), (Some("waiting"), Some(a)), "{r}");
    let block = r["block"].as_u64().unwrap();
    assert_eq!(tab_of(&d, block), tab_of(&d, a));
    assert!(grant_of(&d, "tailnet:sam@example.com").is_none());
    let draft = r["draft"].as_str().unwrap().to_owned();
    // The card goes up after invite_person answers, on its own task.
    d.wait_for("its card", || card_on(&d, block)["id"] == draft.as_str());
    let card = card_on(&d, block);
    // Whose agent it is, and whom, by name (the login is the name here).
    let want = format!("fake-agent (pane %{a}, you started it) wants to bring sam@example.com (");
    assert!(card["message"].as_str().unwrap().starts_with(&want), "{card}");
    let r = agent_mcp(&d, a, "read_invite", json!({ "draft": draft })).unwrap();
    assert_eq!(r["status"], "waiting", "{r}");
    // It may not close or answer its own card.
    let e = agent_mcp(&d, a, "close", json!({ "pane": block })).unwrap_err();
    assert!(e.contains("wasn't started by this agent"), "{e}");
    d.post(&format!("/api/blocks/{block}/call/answer"), json!({ "content": {} }));
    d.wait_for("sent", || {
        agent_mcp(&d, a, "read_invite", json!({ "draft": draft })).is_ok_and(|r| r["status"] == "sent")
    });
    assert!(grant_of(&d, "tailnet:sam@example.com").is_some());
}

/// An intent over the WebSocket as FRIEND: the error it got, if any.
fn intent_as_friend(d: &Daemon, intent: Value) -> Option<String> {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let mut req = format!("ws://127.0.0.1:{}/ws", d.port).into_client_request().unwrap();
        req.headers_mut().insert("Tailscale-User-Login", FRIEND.parse().unwrap());
        let (mut ws, _) = tokio_tungstenite::connect_async(req).await.expect("FRIEND connects");
        let msg = json!({ "type": "intent", "id": 7, "intent": intent });
        ws.send(Message::Text(msg.to_string().into())).await.unwrap();
        let wait = tokio::time::timeout(Duration::from_secs(3), async {
            while let Some(Ok(m)) = ws.next().await {
                if let Message::Text(t) = m
                    && let Ok(v) = serde_json::from_str::<Value>(&t)
                    && v["type"] == "error"
                    && v["id"] == 7
                {
                    return v["message"].as_str().map(str::to_owned);
                }
            }
            None
        });
        wait.await.unwrap_or(None)
    })
}

#[test]
fn closing_an_invite_block_is_the_owners_and_loses_nothing() {
    let (d, pane, _) = shared_daemon(&[]);
    let m = Mcp::bridge(&d, Some(pane));
    let invite = |who: &str| m.call("invite_person", json!({ "who": who, "note": "x" })).unwrap();
    let sent = invite("tailnet:sam@example.com");
    let block = sent["block"].as_u64().unwrap();
    let sent = sent["draft"].as_str().unwrap().to_owned();
    // The card goes up after invite_person answers (`draft` raises it on
    // its own task): answered before then, `answer` isn't a card's.
    d.wait_for("its card", || card_on(&d, block)["id"] == sent.as_str());
    d.post(&format!("/api/blocks/{block}/call/answer"), json!({ "content": {} }));
    assert_eq!(settled(&m, &sent, None)["status"], "sent");
    let waiting = invite("tailnet:kim@example.com")["draft"].as_str().unwrap().to_owned();
    d.wait_for("its card", || card_on(&d, block)["id"] == waiting.as_str());

    // An editor can't close it: by the API, the pane or its tab over the
    // WebSocket. Nor an agent, through MCP's close.
    let (status, text) = d.raw_as(FRIEND, "POST", &format!("/api/panes/{block}/close"), Some(json!({})));
    assert_eq!(status, 403, "{text}");
    let why = intent_as_friend(&d, json!({ "op": "close_pane", "pane": block }));
    assert!(why.as_deref().is_some_and(|w| w.contains("only the session's owner closes")), "{why:?}");
    let why = intent_as_friend(&d, json!({ "op": "close_tab", "tab": tab_of(&d, block) }));
    assert!(why.as_deref().is_some_and(|w| w.contains("only the session's owner closes")), "{why:?}");
    let e = m.call("close", json!({ "pane": block })).unwrap_err();
    assert!(e.contains("only the session's owner closes"), "{e}");
    assert_eq!(as_agent(&d, &format!("/api/panes/{block}/close"), None), 403);
    assert!(invite_blocks(&d).contains(&block), "still open");
    assert_eq!(m.call("read_invite", json!({ "draft": waiting })).unwrap()["status"], "waiting");

    // The owner closes it: what waited is dropped, and said so; what was
    // sent still says so.
    d.post(&format!("/api/panes/{block}/close"), json!({}));
    d.wait_for("it to close", || !invite_blocks(&d).contains(&block));
    let r = m.call("read_invite", json!({ "draft": waiting })).unwrap();
    assert_eq!(r["status"], "dropped", "{r}");
    assert!(r["reason"].as_str().unwrap().contains("closed"), "{r}");
    assert_eq!(m.call("read_invite", json!({ "draft": sent })).unwrap()["status"], "sent");
    assert!(grant_of(&d, "tailnet:kim@example.com").is_none());
}

/// #229: `capabilities` says what this daemon offers the caller: the blocks
/// `show` lists (a Labs flag adds its kind), its tools, whether control is
/// joined, and whether Claude Code's hooks reach the daemon from its pane.
#[tokio::test(flavor = "multi_thread")]
async fn capabilities_says_what_is_here_and_whether_hooks_are_live() {
    let d = Daemon::child();
    let mine = d.get("/api/panes")[0]["id"].as_u64().unwrap();
    let s = bridge_in(&d, Client::named("claude-code"), Some(mine)).await;
    let c = call(&s, "capabilities", json!({})).await;
    let blocks: Vec<&str> = c["blocks"].as_array().unwrap().iter().map(|b| b["kind"].as_str().unwrap()).collect();
    for kind in ["terminal", "agent", "port", "changes", "file"] {
        assert!(blocks.contains(&kind), "{kind} isn't offered: {c}");
    }
    assert!(!blocks.contains(&"workspace"), "workspace without its flag: {c}");
    assert!(c["tools"].as_array().unwrap().iter().any(|t| t == "capabilities"), "{c}");
    assert_eq!(c["control"]["state"], "not_joined", "{c}");
    assert_eq!((c["hooks"]["pane"].as_u64(), c["hooks"]["live"].as_bool()), (Some(mine), Some(false)), "{c}");
    assert!(c["hooks"]["note"].as_str().unwrap().contains("arugula hooks install"), "{c}");

    // A hook from the pane (as `arugula hook` posts Claude Code's
    // PreToolUse): live.
    d.post(
        &format!("/api/panes/{mine}/hook"),
        json!({ "hook_event_name": "PreToolUse", "tool_name": "mcp__arugula__capabilities", "tool_input": {} }),
    );
    let c = call(&s, "capabilities", json!({})).await;
    assert_eq!(c["hooks"]["live"], true, "{c}");
    assert!(c["summary"].as_str().unwrap().contains("hooks live"), "{c}");

    #[cfg(feature = "labs")]
    {
        arugula_proto::flags::set(&d.state, "chant-workspaces", true).unwrap();
        let c = call(&s, "capabilities", json!({})).await;
        assert!(c["blocks"].as_array().unwrap().iter().any(|b| b["kind"] == "workspace"), "{c}");
        assert_eq!(c["flags"], json!(["chant-workspaces"]), "{c}");
    }
    s.cancel().await.unwrap();

    // With no pane, it can't tell.
    let s = bridge_in(&d, Client::named("claude-code"), None).await;
    let c = call(&s, "capabilities", json!({})).await;
    assert_eq!(c["hooks"]["live"], Value::Null, "{c}");
    s.cancel().await.unwrap();
}

/// A fake control's Cloud workspace routes (#1094): one workspace and one
/// tab, whose turn ends a few reads after a prompt (and reads idle once
/// right after it, as control may before its next read of Managoat), and
/// every request's signature header.
#[derive(Clone, Default)]
struct FakeCloud {
    signed: Arc<std::sync::Mutex<Vec<String>>>,
    bodies: Arc<std::sync::Mutex<Vec<Value>>>,
}

/// A fake control's Cloud workspaces (hosted ones, M184): one, `hw_0a`
/// in `prj_a`, its box still being made.
async fn fake_cloud(f: FakeCloud) -> String {
    use axum::{
        Json, Router,
        extract::{Request, State},
        middleware::{self, Next},
        routing::{get, post},
    };
    async fn note(State(f): State<FakeCloud>, req: Request, next: Next) -> axum::response::Response {
        if let Some(h) = req.headers().get("x-arugula-auth").and_then(|h| h.to_str().ok()) {
            f.signed.lock().unwrap().push(format!("{} {h}", req.uri().path()));
        }
        next.run(req).await
    }
    let workspace =
        json!({ "id": "hw_0a", "name": "App box", "project": "prj_a", "project_name": "App", "state": "starting" });
    let (listed, made) = (workspace.clone(), workspace);
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .route(
            "/api/workspaces",
            get(move || {
                let w = listed.clone();
                async move { Json(json!({ "workspaces": [w] })) }
            }),
        )
        .route(
            "/api/projects/prj_a/workspaces",
            post(move |State(f): State<FakeCloud>, Json(body): Json<Value>| {
                let w = made.clone();
                async move {
                    f.bodies.lock().unwrap().push(body);
                    Json(w)
                }
            }),
        )
        .layer(middleware::from_fn_with_state(f.clone(), note))
        .with_state(f);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// #1094: an agent here drives the owner's Cloud workspaces through
/// control, signed as this machine; not joined, it's told so.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_drives_cloud_workspaces_through_control() {
    let fake = FakeCloud::default();
    let url = fake_cloud(fake.clone()).await;
    let d = Daemon::child_with(&[]);
    let s = bridge(&d, Client::named("claude-code")).await;

    let said = refused(&s, "list", json!({ "kind": "cloud_workspaces" })).await;
    assert!(said.contains("hasn't joined Arugula cloud"), "{said}");
    let c = call(&s, "capabilities", json!({})).await;
    assert_eq!(c["control"]["cloud"]["reachable"], false, "{c}");

    // Joined, as `join` leaves it; the running daemon notices.
    let keys = arugula_e2e::DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
    let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        let c = call(&s, "capabilities", json!({})).await;
        if c["control"]["cloud"]["reachable"] == true {
            assert!(c["summary"].as_str().unwrap().contains("Cloud workspaces: yes"), "{c}");
            break;
        }
        assert!(std::time::Instant::now() < deadline, "never reachable: {c}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    // A Cloud workspace is a machine of a project.
    let create = json!({
        "kind": "create", "name": "App box", "apt": ["ffmpeg"], "npm": ["pnpm"],
        "repositories": [{ "url": "https://github.com/example/app" }],
    });
    let why = refused(&s, "cloud", create.clone()).await;
    assert!(why.contains("give project"), "{why}");
    let mut create = create;
    create["project"] = json!("prj_a");
    create["size"] = json!("huge");
    let why = refused(&s, "cloud", create.clone()).await;
    assert!(why.contains("size is small or large"), "{why}");
    create["size"] = json!("large");
    let made = call(&s, "cloud", create).await;
    assert_eq!(made["cloud_workspace"]["id"], "hw_0a", "{made}");
    {
        let bodies = fake.bodies.lock().unwrap();
        assert_eq!(bodies[0]["name"], "App box", "{bodies:?}");
        assert_eq!(bodies[0]["spec"]["repos"], json!(["https://github.com/example/app"]), "{bodies:?}");
        assert_eq!(bodies[0]["spec"]["packages"], json!(["ffmpeg", "pnpm"]), "{bodies:?}");
        assert_eq!(bodies[0]["spec"]["size"], "large", "{bodies:?}");
    }
    let listed = call(&s, "list", json!({ "kind": "cloud_workspaces" })).await;
    let row = &listed["cloud_workspaces"][0];
    assert_eq!((row["kind"].as_str(), row["name"].as_str()), (Some("hosted"), Some("App box")), "{listed}");
    let why = refused(&s, "read_cloud", json!({ "kind": "files", "cloud_workspace": "cw_0a" })).await;
    assert!(why.contains("no cloud workspace cw_0a"), "{why}");
    let why = refused(&s, "wait", json!({ "cloud_workspace": "hw_0a", "tab": "3", "until": "exit" })).await;
    assert!(why.contains("until idle or needs_input"), "{why}");

    // Every call was signed as this machine.
    let signed = fake.signed.lock().unwrap().clone();
    let cloud: Vec<&String> =
        signed.iter().filter(|s| s.starts_with("/api/workspaces") || s.starts_with("/api/projects/")).collect();
    assert!(cloud.len() >= 4, "{signed:?}");
    assert!(cloud.iter().all(|s| s.contains(&format!(" v2 {} ", keys.id()))), "{signed:?}");
    s.cancel().await.unwrap();
    drop(d);
}

/// A fake control's platform for M169's forge operations: one linked PR
/// (`acme/app#1`), drafts kept as rows, sends not built yet (as the
/// platform answers until M168), and every call as it came, with its
/// signature.
#[derive(Clone, Default)]
struct FakeForge {
    calls: Arc<std::sync::Mutex<Vec<(String, Value)>>>,
    drafts: Arc<std::sync::Mutex<Vec<Value>>>,
}

async fn fake_forge(f: FakeForge) -> String {
    use axum::{
        Json, Router,
        extract::State,
        http::{HeaderMap, StatusCode},
        response::{IntoResponse, Response},
        routing::{get, post},
    };
    async fn ops(State(f): State<FakeForge>, h: HeaderMap, Json(b): Json<Value>) -> Response {
        // A machine signs; a CLI comes with its session's cookie.
        let auth = h.get("x-arugula-auth").or(h.get("cookie"));
        let auth = auth.and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
        f.calls.lock().unwrap().push((auth, b.clone()));
        let ok = |result: Value| Json(json!({ "op": b["op"], "v": b["v"], "result": result })).into_response();
        let no = |status: StatusCode, said: &str| (status, Json(json!({ "error": said }))).into_response();
        let linked = b["repo"] == "acme/app" && b["number"] == 1;
        let drafts = f.drafts.lock().unwrap().clone();
        match b["op"].as_str().unwrap_or_default() {
            "pr.get" if linked => ok(json!({
                "item": { "id": "fi_1", "repo": "acme/app", "number": 1, "kind": "pr", "state": "open",
                          "title": "Fix the thing", "labels": [], "author": "alice-gh", "assignees": [],
                          "reviewers": ["bob-gh"], "draft": false, "merge_state": null, "head_ref": "fix",
                          "head_sha": "abc1234def", "base_ref": "main", "created_at": 1, "updated_at": 2 },
                "events": [{ "id": "fev_1", "kind": "review", "actor": "bob-gh", "review_state": "commented", "at": 1 }],
                "drafts": drafts,
            })),
            "pr.get" | "issue.get" | "checks.get" => {
                no(StatusCode::NOT_FOUND, "that repo isn't linked to a project you can read it in")
            }
            "draft.create" => {
                let d = json!({
                    "id": format!("dft_{:032x}", drafts.len() + 1), "project": "prj_1", "repo": b["repo"],
                    "repo_id": 77, "number": b["number"], "kind": b["kind"], "event": b["event"],
                    "title": b["title"], "body": b["body"], "state": "waiting", "author": "a1",
                    "agent": b["agent"], "machine": "m1", "machine_name": "geek", "created_at": 1, "updated_at": 1,
                });
                f.drafts.lock().unwrap().push(d.clone());
                ok(json!({ "draft": d, "created": true }))
            }
            "draft.list" => ok(json!({ "drafts": drafts })),
            "draft.get" => match drafts.into_iter().find(|d| d["id"] == b["draft"]) {
                Some(d) => ok(d),
                None => no(StatusCode::NOT_FOUND, "no such draft"),
            },
            op => (
                StatusCode::NOT_IMPLEMENTED,
                Json(json!({ "error": format!("{op}: sending from Arugula cloud isn't available yet; a draft waits for it"),
                             "reason": "not_yet" })),
            )
                .into_response(),
        }
    }
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .route("/api/forge/ops", post(ops))
        .route(
            "/api/forge/repos/{owner}/{name}",
            get(|| async { Json(json!({ "repo": "acme/app", "linked": true, "project": "prj_1", "repo_id": 77 })) }),
        )
        .with_state(f);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// #1215's done-when, up to the send (M168's): an agent with no PR block
/// open reads a linked PR and drafts a review through MCP, and a person
/// lists and reads the draft with the CLI, whose send says it isn't built
/// yet. MCP has no send.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_drafts_on_a_linked_pr_with_no_block_and_a_person_sees_it() {
    let fake = FakeForge::default();
    let url = fake_forge(fake.clone()).await;
    // A `gh` with no login: a block here never reads with the person's own.
    let bin = std::env::temp_dir().join(format!("arugula-forge-ops-gh-{}", std::process::id()));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("gh"), "#!/bin/sh\nexit 1\n").unwrap();
    std::fs::set_permissions(bin.join("gh"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let api = format!("{url}/github");
    let d = Daemon::child_env(&[], &[("PATH", path.as_str()), ("ARUGULA_GITHUB_API", api.as_str())]);
    let s = bridge(&d, Client::named("claude-code")).await;

    // Reads and drafts, never a send.
    let tools = s.list_all_tools().await.unwrap();
    assert_eq!(
        kinds(&tools, "forge_read"),
        ["pr", "issue", "items", "tracker_fields", "checks", "inbox", "drafts", "draft", "native_issues"]
    );
    assert_eq!(kinds(&tools, "forge_draft"), ["comment", "review", "issue", "open_on_github", "discard"]);
    assert!(tools.iter().all(|t| !t.name.contains("send") || t.name == "send_input"), "a send tool");

    let said = refused(&s, "forge_read", json!({ "kind": "pr", "item": "acme/app#1" })).await;
    assert!(said.contains("hasn't joined Arugula cloud"), "{said}");
    let keys = arugula_e2e::DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
    let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();

    // No block anywhere: read the PR, as soon as the daemon sees it joined.
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let pr = loop {
        let r = call_raw(&s, "forge_read", json!({ "kind": "pr", "item": "https://github.com/acme/app/pull/1" })).await;
        if r.is_error != Some(true) {
            break r.structured_content.unwrap();
        }
        assert!(std::time::Instant::now() < deadline, "never joined: {:?}", r.content);
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert!(pr["summary"].as_str().unwrap().contains("acme/app#1 [pr, open] \"Fix the thing\""), "{pr}");
    assert_eq!(pr["item"]["id"], "fi_1", "{pr}");
    let panes = call(&s, "list", json!({ "kind": "panes" })).await;
    assert!(!panes.to_string().contains("\"forge\""), "no block opened: {panes}");

    let review = json!({ "kind": "review", "item": "acme/app#1", "event": "request_changes", "body": "split it" });
    let drafted = call(&s, "forge_draft", review).await;
    let id = drafted["draft"]["id"].as_str().unwrap().to_owned();
    assert!(drafted["summary"].as_str().unwrap().contains("waits for a person"), "{drafted}");
    let why = refused(&s, "forge_draft", json!({ "kind": "send", "draft": id })).await;
    assert!(why.contains("send"), "{why}");
    let read = call(&s, "forge_read", json!({ "kind": "drafts", "item": "acme/app#1" })).await;
    assert_eq!(read["drafts"][0]["id"], id.as_str(), "{read}");

    // The old read_forge, on a block of the linked repo: the platform's
    // item beside the block's own.
    let block = d.post(
        "/api/blocks",
        json!({ "type": "forge", "config": { "pr": "https://github.com/acme/app/pull/1" }, "local": true }),
    )["block"]
        .as_u64()
        .unwrap();
    let old = call(&s, "read_forge", json!({ "block": block })).await;
    assert_eq!(old["platform"]["item"]["id"], "fi_1", "{old}");
    assert_eq!(old["platform"]["drafts"][0]["id"], id.as_str(), "{old}");
    assert!(old["summary"].as_str().unwrap().contains("linked in Arugula cloud: fi_1"), "{old}");
    {
        let calls = fake.calls.lock().unwrap();
        let (auth, b) = calls.iter().find(|(_, b)| b["op"] == "draft.create").unwrap();
        assert_eq!(
            (b["v"].as_u64(), b["kind"].as_str(), b["event"].as_str(), b["agent"].as_str()),
            (Some(1), Some("review"), Some("REQUEST_CHANGES"), Some("mcp:claude-code"))
        );
        assert!(auth.starts_with(&format!("v2 {} ", keys.id())), "signed as this machine: {auth}");
    }
    s.cancel().await.unwrap();

    // A person, with the CLI logged in to the same control.
    let home = d.state.join("cli-home");
    let config = home.join("arugula");
    std::fs::create_dir_all(&config).unwrap();
    let saved = json!({ "url": url, "cookie": "ilg_session=cli", "account": "a1", "login": "me" });
    std::fs::write(config.join("cli-session.json"), saved.to_string()).unwrap();
    let bin = cli_bin();
    let cli = move |args: &[&str], agent: bool| {
        let mut c = arugula_testkit::command(&bin);
        c.args(args).env("XDG_CONFIG_HOME", &home).env("ARUGULA_STATE_DIR", home.join("state"));
        c.env_remove("CLAUDECODE").env_remove("AI_AGENT");
        if agent {
            c.env("CLAUDECODE", "1");
        }
        let out = c.output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
        (out.status.success(), text)
    };
    let run = |args: &'static [&'static str], agent: bool| {
        let cli = cli.clone();
        tokio::task::spawn_blocking(move || cli(args, agent))
    };
    let (ok, ls) = run(&["draft", "ls"], false).await.unwrap();
    assert!(ok, "{ls}");
    assert!(ls.contains(&id) && ls.contains("review (request_changes) on acme/app#1"), "{ls}");
    assert!(ls.contains("by mcp:claude-code on geek"), "{ls}");
    let cli2 = cli.clone();
    let shown_id = id.clone();
    let (ok, shown) = tokio::task::spawn_blocking(move || cli2(&["draft", "show", &shown_id], false)).await.unwrap();
    assert!(ok && shown.contains("split it"), "{shown}");
    let (ok, view) = run(&["pr", "view", "acme/app#1"], false).await.unwrap();
    assert!(ok && view.contains("Fix the thing") && view.contains("fix (abc1234) → main"), "{view}");
    assert!(view.contains(&id), "the draft on the PR: {view}");
    let cli3 = cli.clone();
    let send_id = id.clone();
    let (ok, sent) = tokio::task::spawn_blocking(move || cli3(&["draft", "send", &send_id], false)).await.unwrap();
    assert!(!ok && sent.contains("isn't available yet"), "M168's: {sent}");
    let cli4 = cli.clone();
    let (ok, agent) = tokio::task::spawn_blocking(move || cli4(&["draft", "send", &id], true)).await.unwrap();
    assert!(!ok && agent.contains("an agent doesn't send"), "{agent}");
    // A comment from the CLI: the person's sends (not built yet), an
    // agent's is a draft.
    let (ok, c) = run(&["pr", "comment", "acme/app#1", "lgtm"], true).await.unwrap();
    assert!(ok && c.contains("waits for a person"), "{c}");
    let (ok, c) = run(&["pr", "comment", "acme/app#1", "lgtm"], false).await.unwrap();
    assert!(!ok && c.contains("--draft"), "{c}");

    // Every CLI call came with its session, at version 1.
    let calls = fake.calls.lock().unwrap();
    assert!(calls.iter().all(|(_, b)| b["v"] == 1), "{calls:?}");
    let by_cli = calls.iter().filter(|(a, _)| a == "ilg_session=cli").count();
    assert!(by_cli >= 6, "{calls:?}");
    let comment = calls.iter().rev().find(|(_, b)| b["op"] == "draft.create").unwrap();
    assert_eq!((comment.1["kind"].as_str(), comment.1["agent"].as_str()), (Some("comment"), Some("cli")));
    assert_eq!(calls.last().unwrap().1["op"], "pr.comment");
    drop(d);
}

/// A fake control's platform for M198's thread routes: one channel the
/// machine's grants reach, a message that mentions its agents (`me`) and
/// one its owner's agent wrote, posts kept, search by `q`, a refusal for
/// a room it isn't granted, and every call as it came: its path and
/// query, its signature, its body.
#[derive(Clone, Default)]
struct FakeThreads {
    me: String,
    calls: Arc<std::sync::Mutex<Vec<(String, String, Value)>>>,
}

async fn fake_threads(f: FakeThreads) -> String {
    use axum::{
        Json, Router,
        body::Bytes,
        extract::{Path, Request, State},
        http::StatusCode,
        middleware::{self, Next},
        response::IntoResponse,
        routing::{get, post},
    };
    async fn note(State(f): State<FakeThreads>, req: Request, next: Next) -> axum::response::Response {
        let at = req.uri().to_string();
        if at.starts_with("/api/daemon/chat/") {
            let auth = req.headers().get("x-arugula-auth").and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
            let (parts, body) = req.into_parts();
            let bytes: Bytes = axum::body::to_bytes(body, 1 << 20).await.unwrap();
            f.calls.lock().unwrap().push((at, auth, serde_json::from_slice(&bytes).unwrap_or_default()));
            return next.run(Request::from_parts(parts, bytes.into())).await;
        }
        next.run(req).await
    }
    let room = json!({ "id": "ch_general", "kind": "channel", "team": "t1", "name": "general", "target": null,
                       "project": null, "with": null, "last": 2, "last_mention": 1,
                       "powers": ["threads.post", "threads.read"], "writable": true });
    let reach =
        json!([{ "kind": "project", "id": "prj_t1", "name": "acme", "powers": ["threads.post", "threads.read"] }]);
    let (r1, r2) = (room.clone(), room);
    let me = f.me.clone();
    let messages = move || {
        json!([
            { "seq": 1, "at": 1, "author": "a2", "name": "Sam", "text": "@geek can you look?", "quote": null,
              "pane": null, "mentions": [me.clone()], "edited": null, "deleted": null, "imported": null, "agent": null,
              "files": [{ "id": "cf_1", "name": "shot.png", "mime": "image/png", "kind": "image", "size": 18,
                          "url": "/api/daemon/chat/rooms/ch_general/files/cf_1" }] },
            { "seq": 2, "at": 2, "author": "a1", "name": "Jake", "text": "on it", "quote": null, "pane": null,
              "mentions": [], "edited": null, "deleted": null, "imported": null,
              "agent": { "machine": "m1", "machine_name": "geek" } },
        ])
    };
    let found = messages.clone();
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .route(
            "/api/daemon/chat/rooms",
            get(move || {
                let (room, reach) = (r1.clone(), reach.clone());
                // Arugula #2166: an account with a staff room and thousands
                // of issue threads, as Jake's had.
                let staff = json!({ "id": "ob_staff", "kind": "object", "team": null, "name": "staff",
                                    "target": null, "project": "prj_t1", "with": null, "last": 9,
                                    "last_mention": null, "powers": ["threads.post", "threads.read"],
                                    "writable": true, "staff": true,
                                    "lead": { "session": "cos", "machine_name": "geek" } });
                let issues = (0..4000).map(|n| {
                    json!({ "id": format!("ob_{n}"), "kind": "object", "team": null,
                            "name": format!("issue #{n}: a title long enough to look like one people write"),
                            "target": format!("iss_{n}"), "project": "prj_t1", "with": null, "last": 3,
                            "last_mention": null, "powers": ["threads.post", "threads.read"], "writable": true })
                });
                let rooms: Vec<Value> = [room, staff].into_iter().chain(issues).collect();
                async move { Json(json!({ "rooms": rooms, "reach": reach })) }
            }),
        )
        .route(
            "/api/daemon/chat/rooms/{id}/messages",
            get(move |Path(id): Path<String>| {
                let (room, ms) = (r2.clone(), messages());
                async move {
                    if id != "ch_general" {
                        return (StatusCode::NOT_FOUND, Json(json!({ "error": "no such room" }))).into_response();
                    }
                    Json(json!({ "room": room, "messages": [ms[0].clone()], "more": false })).into_response()
                }
            })
            .post(|Path(id): Path<String>| async move {
                if id == "dm_ab" {
                    let why = "geek has no threads.post grant over your DMs: its owner gives it with `arugula grants add geek threads.post --dms`";
                    return (StatusCode::FORBIDDEN, Json(json!({ "error": why, "reason": "agent_ungranted" })))
                        .into_response();
                }
                // Arugula #2411: a reply's seq as the parent goes under its
                // thread's first message, 2, and control says so.
                if id == "ch_reply" {
                    return Json(json!({ "seq": 9, "mentions": [], "unreached": [], "pushed": [], "parent": 2 }))
                        .into_response();
                }
                Json(json!({ "seq": 3, "mentions": ["a2"], "unreached": ["nobody"], "pushed": [],
                                  "nobody": "No one was told: @mention a person or an agent." })).into_response()
            }),
        )
        .route(
            // #538: a room's file, by the machine's grant; another room's
            // refused as control refuses a room the grants don't reach.
            "/api/daemon/chat/rooms/{id}/files/{file}",
            get(|Path((id, file)): Path<(String, String)>| async move {
                // #1028: bigger than an upload, as chat takes it, in chunks
                // with no length said.
                if (id.as_str(), file.as_str()) == ("ch_general", "cf_big") {
                    let chunks = (0..CHAT_BIG / CHAT_BIG_CHUNK)
                        .map(|_| Ok::<_, std::io::Error>(axum::body::Bytes::from(vec![7u8; CHAT_BIG_CHUNK])));
                    return axum::body::Body::from_stream(futures_util::stream::iter(chunks)).into_response();
                }
                if (id.as_str(), file.as_str()) != ("ch_general", "cf_1") {
                    let why = "geek has no threads.read grant over that room";
                    return (StatusCode::FORBIDDEN, Json(json!({ "error": why, "reason": "agent_ungranted" })))
                        .into_response();
                }
                let disposition = "inline; filename=\"shot.png\"; filename*=UTF-8''shot.png";
                ([("content-type", "image/png"), ("content-disposition", disposition)], CHAT_PNG.to_vec())
                    .into_response()
            }),
        )
        .route(
            // Arugula #2416: a ticket for a file of any size, up to this
            // control's 8 MB; `ch_old`'s control is from before tickets.
            "/api/daemon/chat/rooms/{id}/file-tickets",
            post(|Path(id): Path<String>, Json(a): Json<Value>| async move {
                if id == "ch_old" {
                    return StatusCode::NOT_FOUND.into_response();
                }
                if a["size"].as_u64().unwrap() > 8 << 20 {
                    return (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({ "error": "a file is at most 8 MB" })))
                        .into_response();
                }
                let token = format!("tk_{}", a["size"]);
                Json(json!({ "url": format!("/api/chat/uploads/{token}"), "max": 8 << 20, "expires": 1 }))
                    .into_response()
            }),
        )
        .route(
            "/api/daemon/chat/rooms/{id}/files",
            post(|Path(id): Path<String>, body: Bytes| async move {
                Json(json!({ "id": format!("cf_signed_{id}_{}", body.len()) }))
            }),
        )
        .route(
            "/api/chat/uploads/{token}",
            post(|State(f): State<FakeThreads>, Path(token): Path<String>, req: Request| async move {
                let signed = req.headers().contains_key("x-arugula-auth");
                let bytes = axum::body::to_bytes(req.into_body(), 64 << 20).await.unwrap();
                let at = format!("/api/chat/uploads/{token}");
                let png = bytes.starts_with(b"\x89PNG");
                f.calls.lock().unwrap().push((at, String::new(), json!({ "len": bytes.len(), "signed": signed, "png": png })));
                Json(json!({ "id": format!("cf_{token}") }))
            }),
        )
        .route(
            "/api/daemon/chat/replies",
            get(|| async {
                let m = |seq: i64, text: &str, agent: Value| {
                    json!({ "seq": seq, "at": seq, "author": "a2", "name": "Sam", "text": text, "quote": null,
                            "pane": null, "mentions": [], "edited": null, "deleted": null, "imported": null,
                            "agent": agent })
                };
                // #1029: a reply's file, listed as a room's read lists it.
                let with_file = |mut m: Value| {
                    m["files"] = json!([{ "id": "cf_2", "name": "log.txt", "mime": "text/plain", "kind": "file",
                                          "size": 5, "url": "/api/daemon/chat/rooms/ch_general/files/cf_2" }]);
                    m
                };
                let geek = json!({ "machine": "m1", "machine_name": "geek" });
                Json(json!({ "threads": [
                    { "room": "ch_general", "room_name": "general", "root": m(1, "Plan for the beta\nmore", geek.clone()),
                      "replies": [m(4, "one", Value::Null), with_file(m(6, "two", Value::Null))] },
                    { "room": "ch_general", "room_name": "general", "root": m(2, "Deploy?", geek),
                      "replies": [m(5, "three", Value::Null)] },
                ] }))
            }),
        )
        .route(
            "/api/daemon/chat/search",
            get(move || {
                let ms = found();
                async move { Json(json!({ "found": [{ "room": "ch_general", "message": ms[1].clone() }] })) }
            }),
        )
        .layer(middleware::from_fn_with_state(f.clone(), note))
        .with_state(f);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// What [`fake_threads`] serves as a room's file.
const CHAT_PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot really";
/// The size of [`fake_threads`]' big file, `cf_big`, past an upload's 20
/// MB, and of each chunk it comes in.
const CHAT_BIG: usize = 25 << 20;
const CHAT_BIG_CHUNK: usize = 64 << 10;

/// Arugula #2416: an agent's file past a signed body's 1 MiB goes up with
/// a ticket, its bytes unsigned; one past control's limit is refused at the
/// ticket, before any is sent, naming the limit. A control from before
/// tickets still takes a small file signed, and a big one is refused with
/// its 1 MB named.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_big_file_goes_up_with_a_ticket() {
    let d = Daemon::child_with(&[]);
    let s = bridge(&d, Client::named("claude-code")).await;
    let keys = arugula_e2e::DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let fake = FakeThreads { me: format!("machine:{}", keys.id()), ..Default::default() };
    let url = fake_threads(fake.clone()).await;
    let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
    let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while call(&s, "capabilities", json!({})).await["control"]["threads"]["live"] != true {
        assert!(std::time::Instant::now() < deadline, "never live");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let dir = std::env::temp_dir().join(format!("arugula-2416-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |name: &str, len: usize| {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.resize(len, 7);
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path.to_str().unwrap().to_owned()
    };
    let (shot, huge, small) = (file("shot.png", 5 << 20), file("huge.png", 9 << 20), file("small.png", 4000));

    call(&s, "post_thread", json!({ "room": "iss_0123", "text": "screens", "files": [shot] })).await;
    let why = refused(&s, "post_thread", json!({ "room": "iss_0123", "files": [huge] })).await;
    assert!(why.contains("a file is at most 8 MB"), "{why}");
    call(&s, "post_thread", json!({ "room": "ch_old", "text": "old", "files": [small] })).await;
    let why = refused(&s, "post_thread", json!({ "room": "ch_old", "files": [shot] })).await;
    assert!(why.contains("at most 1 MB until it's updated"), "{why}");
    std::fs::remove_dir_all(&dir).unwrap();

    let calls = fake.calls.lock().unwrap().clone();
    let uploads: Vec<_> = calls.iter().filter(|(p, _, _)| p.starts_with("/api/chat/uploads/")).collect();
    assert_eq!(uploads.len(), 1, "only the ticketed file's bytes went up: {calls:?}");
    assert_eq!(uploads[0].2, json!({ "len": 5 << 20, "signed": false, "png": true }), "{calls:?}");
    let ask =
        calls.iter().find(|(p, _, b)| p == "/api/daemon/chat/rooms/iss_0123/file-tickets" && b["size"] == 5 << 20);
    assert_eq!(ask.unwrap().2, json!({ "name": "shot.png", "size": 5 << 20 }), "{calls:?}");
    let posts: Vec<_> = calls.iter().filter(|(p, _, _)| p.ends_with("/messages")).map(|c| &c.2["files"]).collect();
    assert_eq!(posts, [&json!([format!("cf_tk_{}", 5 << 20)]), &json!(["cf_signed_ch_old_4000"])], "{calls:?}");
}

/// M198: an agent lists, reads (its mentions too), searches and posts in
/// the owner's conversations through control, signed as this machine, with
/// no thread kept here; capabilities says they're live. Not joined, it's
/// told so; a refusal says how to grant.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_reads_and_posts_in_conversations_through_control() {
    let d = Daemon::child_with(&[]);
    let s = bridge(&d, Client::named("claude-code")).await;
    let said = refused(&s, "read_thread", json!({ "room": "ch_general" })).await;
    assert!(said.contains("hasn't joined Arugula cloud"), "{said}");
    let c = call(&s, "capabilities", json!({})).await;
    assert_eq!(c["control"]["threads"]["live"], false, "{c}");

    let keys = arugula_e2e::DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let fake = FakeThreads { me: format!("machine:{}", keys.id()), ..Default::default() };
    let url = fake_threads(fake.clone()).await;
    let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
    let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let c = loop {
        let c = call(&s, "capabilities", json!({})).await;
        if c["control"]["threads"]["live"] == true {
            break c;
        }
        assert!(std::time::Instant::now() < deadline, "never live: {c}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert!(c["summary"].as_str().unwrap().contains("conversations: yes"), "{c}");
    assert_eq!(c["control"]["threads"]["scopes"][0]["name"], "acme", "{c}");

    let listed = call(&s, "list", json!({ "kind": "threads" })).await;
    assert_eq!(listed["threads"][0]["id"], "ch_general", "{listed}");
    assert!(
        listed["summary"].as_str().unwrap().contains("#general (threads.post, threads.read), mentioned you at seq 1")
    );
    // Arugula #2166: the issue threads are left out unless asked for, and
    // then come a page at a time, each small enough to read.
    assert_eq!(listed["threads"].as_array().map(Vec::len), Some(2), "{listed}");
    assert_eq!(listed["more"], false, "{listed}");
    assert!(listed["summary"].as_str().unwrap().contains("Left out: 4000 threads on issues and PRs"), "{listed}");
    let staff = call(&s, "list", json!({ "kind": "threads", "room_kind": "staff" })).await;
    assert!(staff["summary"].as_str().unwrap().starts_with("1: ob_staff staff"), "{staff}");
    assert!(staff["summary"].as_str().unwrap().contains("led by cos on geek"), "{staff}");
    let (mut after, mut seen) = (json!(null), 0);
    loop {
        let page = call(&s, "list", json!({ "kind": "threads", "objects": true, "limit": 200, "after": after })).await;
        assert!(page.to_string().len() < 50_000, "{}", page.to_string().len());
        seen += page["threads"].as_array().unwrap().len();
        if page["more"] == false {
            break;
        }
        after = page["next"].clone();
    }
    assert_eq!(seen, 4002);
    let why = refused(&s, "list", json!({ "kind": "threads", "room_kind": "pr" })).await;
    assert!(why.contains("room_kind: one of channel, dm, staff"), "{why}");

    let read = call(&s, "read_thread", json!({ "room": "ch_general", "after_seq": 0, "mentions_only": true })).await;
    assert_eq!((&read["messages"][0]["seq"], &read["next_after_seq"]), (&json!(1), &json!(1)), "{read}");
    assert_eq!(read["messages"][0]["mentions_you"], true, "{read}");
    assert!(read["summary"].as_str().unwrap().contains("[1] Sam: @geek can you look?"), "{read}");
    // #538: its file is listed by id, and saved beside the caller's pane to
    // read; a room the grants don't reach is refused, nothing saved. #1859:
    // each file names the call that saves it, and no url.
    let said = read["summary"].as_str().unwrap();
    let call_1 = r#"read_thread {room: "ch_general", file: "cf_1"}"#;
    assert!(said.contains(&format!("[files: shot.png (image/png, 18 bytes; {call_1} saves it)]")), "{said}");
    assert!(said.contains("Each file's read_thread call above saves it here") && !said.contains("/api/"), "{said}");
    assert_eq!(read["messages"][0]["files"][0]["read"], call_1, "{read}");
    assert!(read["messages"][0]["files"][0]["url"].is_null(), "{read}");
    let why = refused(&s, "read_thread", json!({ "room": "ch_general", "file": "cf_1" })).await;
    assert!(why.contains("beside your pane"), "{why}");
    let mine = d.get("/api/panes")[0]["id"].as_u64().unwrap();
    let inside = bridge_in(&d, Client::named("claude-code"), Some(mine)).await;
    let saved = call(&inside, "read_thread", json!({ "room": "ch_general", "file": "cf_1" })).await;
    let path = saved["path"].as_str().unwrap();
    assert!(path.ends_with(".png") && path.contains(&format!("arugula-uploads/{mine}/")), "{saved}");
    assert_eq!(std::fs::read(path).unwrap(), CHAT_PNG, "{saved}");
    assert!(saved["summary"].as_str().unwrap().starts_with("Saved shot.png (18 bytes) from ch_general to "), "{saved}");
    // #1028: a file as big as chat takes is saved as it comes.
    let big = call(&inside, "read_thread", json!({ "room": "ch_general", "file": "cf_big" })).await;
    assert_eq!(big["bytes"], CHAT_BIG, "{big}");
    let path = big["path"].as_str().unwrap();
    assert_eq!(std::fs::metadata(path).unwrap().len(), CHAT_BIG as u64, "{big}");
    std::fs::remove_file(path).unwrap();
    let why = refused(&inside, "read_thread", json!({ "room": "dm_ab", "file": "cf_1" })).await;
    assert!(why.contains("no threads.read grant"), "{why}");
    let why = refused(&inside, "read_thread", json!({ "room": "ch_general", "file": "../.." })).await;
    assert!(why.contains("a file's id"), "{why}");
    inside.cancel().await.unwrap();
    // #580: the unread replies to this machine's agents' posts, by thread; no room.
    let unread = call(&s, "read_thread", json!({ "replies": true })).await;
    assert_eq!(unread["threads"].as_array().map(Vec::len), Some(2), "{unread}");
    assert_eq!(unread["threads"][0]["root"]["seq"], 1, "{unread}");
    let seqs: Vec<_> = unread["threads"][0]["replies"].as_array().unwrap().iter().map(|m| m["seq"].clone()).collect();
    assert_eq!(seqs, [json!(4), json!(6)], "{unread}");
    let said = unread["summary"].as_str().unwrap();
    assert!(
        said.contains("3 unread replies in 2 thread(s)")
            && said.contains("ch_general thread 1 (Sam's agent on geek: Plan for the beta)"),
        "{said}"
    );
    assert!(
        said.contains(r#"[6] Sam: two  [files: log.txt (text/plain, 5 bytes; read_thread {room: "ch_general", file: "cf_2"} saves it)]"#),
        "{said}"
    );
    assert_eq!(unread["threads"][0]["replies"][1]["files"][0]["id"], "cf_2", "{unread}");
    let found = call(&s, "search_threads", json!({ "q": "on it*", "team": "t1" })).await;
    assert_eq!(found["found"][0]["message"]["by"], "Jake's agent on geek", "{found}");

    let posted = call(&s, "post_thread", json!({ "room": "iss_0123", "text": "looking, @sam" })).await;
    assert_eq!(posted["seq"], 3, "{posted}");
    let summary = posted["summary"].as_str().unwrap();
    assert!(
        summary.contains("labelled as your person's agent") && summary.contains("@nobody reached nobody"),
        "{summary}"
    );
    // #1530: control's advice for a post that reached nobody, on its own line.
    assert!(summary.contains("\nNo one was told: @mention a person or an agent."), "{summary}");
    // Arugula #2411: a reply's seq as the parent is answered under its root,
    // and the answer says so.
    let moved = call(&s, "post_thread", json!({ "room": "ch_reply", "text": "done", "parent": 7 })).await;
    let summary = moved["summary"].as_str().unwrap();
    assert!(summary.starts_with("Posted as seq 9 in the thread of 2 in ch_reply"), "{summary}");
    assert!(summary.contains("\nSeq 7 is a reply in the thread of 2, so it went under 2"), "{summary}");
    // A control from before #2411 sends no parent: the answer names the one
    // asked for, as it did, and says nothing of a move.
    let old = call(&s, "post_thread", json!({ "room": "iss_0123", "text": "and", "parent": 5 })).await;
    let summary = old["summary"].as_str().unwrap();
    assert!(summary.starts_with("Posted as seq 3 in the thread of 5 in iss_0123"), "{summary}");
    assert!(!summary.contains("is a reply"), "{summary}");
    let why = refused(&s, "post_thread", json!({ "room": "dm_ab", "text": "hi" })).await;
    assert!(why.contains("arugula grants add geek threads.post --dms"), "{why}");
    let why = refused(&s, "read_thread", json!({ "room": "ch_nope" })).await;
    assert!(why.contains("no such room"), "{why}");

    let calls = fake.calls.lock().unwrap().clone();
    let paths: Vec<&str> = calls.iter().map(|(p, _, _)| p.as_str()).collect();
    assert!(paths.contains(&"/api/daemon/chat/rooms/ch_general/messages?after=0&mentions=true"), "{paths:?}");
    assert!(paths.contains(&"/api/daemon/chat/search?q=on+it*&team=t1"), "{paths:?}");
    assert!(paths.contains(&"/api/daemon/chat/replies"), "{paths:?}");
    assert!(paths.contains(&"/api/daemon/chat/rooms/ch_general/files/cf_1"), "{paths:?}");
    let post = calls
        .iter()
        .find(|(p, _, b)| p == "/api/daemon/chat/rooms/iss_0123/messages" && b["text"] == "looking, @sam")
        .unwrap();
    // Each post goes with a key (Arugula #2032), sent again only after a lost answer.
    let mut body = post.2.clone();
    let key = body.as_object_mut().unwrap().remove("key").unwrap();
    assert_eq!(key.as_str().map(str::len), Some(32), "{key}");
    assert_eq!(body, json!({ "text": "looking, @sam" }));
    assert!(calls.iter().all(|(_, auth, _)| auth.starts_with(&format!("v2 {} ", keys.id()))), "{calls:?}");
    assert!(!d.state.join("threads").exists(), "no thread kept here");
    s.cancel().await.unwrap();
}

/// A fake control's platform for M200's native issues: one project
/// (`prj_1`) whose issues are kept, their threads' comments, the machine's
/// `issues.write` grant (off until `granted`), GitHub drafts through
/// `/api/forge/ops`, and every call as it came: method and path, its
/// signature, its body.
#[derive(Clone, Default)]
struct FakeNative {
    granted: Arc<std::sync::atomic::AtomicBool>,
    issues: Arc<std::sync::Mutex<Vec<Value>>>,
    comments: Arc<std::sync::Mutex<Vec<(String, String)>>>,
    calls: Arc<std::sync::Mutex<Vec<(String, String, Value)>>>,
}

async fn fake_native(f: FakeNative) -> String {
    use axum::{
        Json, Router,
        extract::{Request, State},
        http::StatusCode,
        response::{IntoResponse, Response},
        routing::{get, post},
    };
    async fn any(State(f): State<FakeNative>, req: Request) -> Response {
        let (method, at) = (req.method().to_string(), req.uri().to_string());
        let auth = req.headers().get("x-arugula-auth").and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
        let bytes = axum::body::to_bytes(req.into_body(), 1 << 20).await.unwrap();
        let b: Value = serde_json::from_slice(&bytes).unwrap_or_default();
        f.calls.lock().unwrap().push((format!("{method} {at}"), auth, b.clone()));
        let no = |status: StatusCode, said: &str| (status, Json(json!({ "error": said }))).into_response();
        let path = at.split('?').next().unwrap_or_default().to_owned();
        let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let find = |id: &str| f.issues.lock().unwrap().iter().position(|i| i["id"] == id);
        match (method.as_str(), segs.as_slice()) {
            ("GET", ["api", "daemon", "chat", "rooms"]) => Json(json!({ "rooms": [], "reach": [
                { "kind": "project", "id": "prj_1", "name": "acme",
                  "powers": ["issues.write", "threads.post", "threads.read"] }] }))
            .into_response(),
            ("GET", ["api", "daemon", "issue-home"]) if at.contains("repo=acme%2Fnew") => {
                no(StatusCode::NOT_FOUND, "acme/new is linked to none of your projects")
            }
            ("GET", ["api", "daemon", "issue-home"]) => Json(json!({
                "project": "prj_1", "home": "native", "chosen": false, "repos": [],
                "native_issues": f.issues.lock().unwrap().len(), "both": false,
            }))
            .into_response(),
            ("POST", ["api", "daemon", "projects", "prj_1", "issues"]) => {
                if !f.granted.load(Ordering::SeqCst) {
                    let why = "geek has no issues.write grant over acme: its owner gives it with `arugula grants add geek issues.write --project prj_1`, or turns on geek for acme under Settings, Agents in conversations, on your machines page";
                    return (StatusCode::FORBIDDEN, Json(json!({ "error": why, "reason": "agent_ungranted" })))
                        .into_response();
                }
                let mut issues = f.issues.lock().unwrap();
                let n = issues.len() + 1;
                let i = json!({
                    "id": format!("iss_{n:032x}"), "project": "prj_1", "number": n, "title": b["title"],
                    "body": b["body"], "state": "open", "close_reason": null, "author": "a1",
                    "agent": { "machine": "m1", "machine_name": "geek" }, "labels": b["labels"],
                    "assignees": b["assignees"], "github": null, "created_at": 1, "updated_at": 1, "closed_at": null,
                });
                issues.push(i.clone());
                Json(i).into_response()
            }
            ("GET", ["api", "daemon", "projects", "prj_1", "issues"]) => {
                Json(json!({ "project": "prj_1", "issues": f.issues.lock().unwrap().clone(), "more": false }))
                    .into_response()
            }
            ("GET", ["api", "daemon", "projects", "prj_1", "issues", n]) => {
                match f.issues.lock().unwrap().iter().find(|i| n.parse::<u64>().is_ok_and(|n| i["number"] == n)) {
                    Some(i) => Json(i.clone()).into_response(),
                    None => no(StatusCode::NOT_FOUND, "no such issue"),
                }
            }
            ("GET", ["api", "daemon", "issues", id]) => match find(id) {
                Some(at) => Json(f.issues.lock().unwrap()[at].clone()).into_response(),
                None => no(StatusCode::NOT_FOUND, "no such issue"),
            },
            ("GET", ["api", "daemon", "issues", id, "events"]) => Json(json!({ "issue": id, "events": [
                { "id": 1, "kind": "opened", "actor": "a1", "agent": { "machine": "m1", "machine_name": "geek" },
                  "at": 1, "detail": {} }] }))
            .into_response(),
            ("PATCH", ["api", "daemon", "issues", id]) => {
                if !f.granted.load(Ordering::SeqCst) {
                    let why = "geek has no issues.write grant over acme";
                    return (StatusCode::FORBIDDEN, Json(json!({ "error": why, "reason": "agent_ungranted" })))
                        .into_response();
                }
                let Some(at) = find(id) else { return no(StatusCode::NOT_FOUND, "no such issue") };
                let mut issues = f.issues.lock().unwrap();
                let i = &mut issues[at];
                let mut events = vec![];
                if let Some(s) = b["state"].as_str() {
                    i["state"] = json!(s);
                    i["close_reason"] =
                        if s == "closed" { json!(b["reason"].as_str().unwrap_or("completed")) } else { Value::Null };
                    events.push(
                        json!({ "id": 2, "kind": if s == "closed" { "closed" } else { "reopened" }, "actor": "a1",
                                        "agent": { "machine": "m1", "machine_name": "geek" }, "at": 2, "detail": {} }),
                    );
                }
                Json(json!({ "issue": i.clone(), "events": events })).into_response()
            }
            ("GET", ["api", "daemon", "chat", "rooms", id, "messages"]) => {
                let ms: Vec<Value> = f
                    .comments
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|(on, _)| on == id)
                    .enumerate()
                    .map(|(n, (_, text))| {
                        json!({ "seq": n + 1, "at": 1, "author": "a1", "name": "Jake", "text": text,
                        "agent": { "machine": "m1", "machine_name": "geek" }, "mentions": [] })
                    })
                    .collect();
                Json(json!({ "room": { "id": "ob_1", "kind": "object", "target": id }, "messages": ms, "more": false }))
                    .into_response()
            }
            ("POST", ["api", "daemon", "chat", "rooms", id, "messages"]) => {
                let mut cs = f.comments.lock().unwrap();
                cs.push(((*id).to_owned(), b["text"].as_str().unwrap_or_default().to_owned()));
                let seq = cs.iter().filter(|(on, _)| on == id).count();
                Json(json!({ "seq": seq, "mentions": [], "unreached": [], "pushed": [] })).into_response()
            }
            ("GET", ["api", "projects", "prj_1", "repos"]) => Json(json!({
                "project": "prj_1", "repos": [{ "full_name": "acme/app", "private": true, "purge_after": null }],
            }))
            .into_response(),
            ("POST", ["api", "projects", "prj_1", "repos"]) => {
                Json(json!({ "full_name": b["repo"], "private": false, "purge_after": null })).into_response()
            }
            ("POST", ["api", "forge", "ops"]) if b["op"] == "draft.create" => {
                let d = json!({
                    "id": "dft_00000000000000000000000000000001", "project": "prj_1", "repo": b["repo"],
                    "repo_id": 77, "number": b["number"], "kind": b["kind"], "event": null, "title": null,
                    "body": b["body"], "state": "waiting", "author": "a1", "agent": b["agent"], "machine": "m1",
                    "machine_name": "geek", "created_at": 1, "updated_at": 1,
                });
                Json(json!({ "op": b["op"], "v": b["v"], "result": { "draft": d, "created": true } })).into_response()
            }
            _ => no(StatusCode::NOT_FOUND, &format!("no route {method} {path}")),
        }
    }
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .fallback(any)
        .with_state(f);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// #1271's done-when: an agent with a grant files a native issue, comments
/// on it and closes it over MCP, each landing at once, signed as this
/// machine; refused saying how to grant before it has one. The same agent
/// drafting on a GitHub issue still makes a draft, and a native issue is
/// never drafted on. `#N` means the current project: the one this pane's
/// clone's GitHub repo is linked to.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_files_comments_on_and_closes_a_native_issue() {
    let d = Daemon::child_with(&[]);
    let keys = arugula_e2e::DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let fake = FakeNative::default();
    let url = fake_native(fake.clone()).await;
    let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
    let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();

    // The agent's pane is in a clone of acme/app.
    let dir = d.sessions.join("app");
    std::fs::create_dir_all(&dir).unwrap();
    for args in [&["init", "-q"][..], &["remote", "add", "origin", "git@github.com:acme/app.git"]] {
        assert!(Command::new("git").arg("-C").arg(&dir).args(args).status().unwrap().success());
    }
    let s0 = bridge(&d, Client::named("claude-code")).await;
    let pane = call(&s0, "run", json!({ "cwd": dir })).await["pane"].as_u64().unwrap();
    let s = bridge_in(&d, Client::named("claude-code"), Some(pane)).await;
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        let c = call(&s, "capabilities", json!({})).await;
        if c["control"]["threads"]["live"] == true {
            assert!(c["control"]["threads"]["note"].as_str().unwrap().contains("issue_write"), "{c}");
            break;
        }
        assert!(std::time::Instant::now() < deadline, "never live: {c}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    let file = json!({ "kind": "create", "title": "The canary fails", "body": "since 9:00", "labels": ["bug"] });
    let why = refused(&s, "issue_write", file.clone()).await;
    assert!(why.contains("arugula grants add geek issues.write --project prj_1"), "{why}");
    fake.granted.store(true, Ordering::SeqCst);
    let filed = call(&s, "issue_write", file).await;
    let id = filed["issue"]["id"].as_str().unwrap().to_owned();
    assert!(filed["summary"].as_str().unwrap().contains("Filed #1 [open] \"The canary fails\""), "{filed}");
    assert!(filed["summary"].as_str().unwrap().contains("now, as your person's agent"), "{filed}");

    let commented = call(&s, "issue_write", json!({ "kind": "comment", "issue": "#1", "text": "bisected it" })).await;
    assert_eq!(commented["comment"]["seq"], 1, "{commented}");
    // A refused close leaves no comment behind.
    fake.granted.store(false, Ordering::SeqCst);
    let close = json!({ "kind": "close", "issue": id, "reason": "completed", "comment": "fixed" });
    assert!(refused(&s, "issue_write", close).await.contains("issues.write"));
    assert_eq!(fake.comments.lock().unwrap().len(), 1, "no stray comment");
    fake.granted.store(true, Ordering::SeqCst);
    let close =
        json!({ "kind": "close", "issue": id, "reason": "completed", "comment": "fixed", "picked": "Keep both" });
    let closed = call(&s, "issue_write", close).await;
    assert_eq!((&closed["issue"]["state"], &closed["comment"]["seq"]), (&json!("closed"), &json!(2)), "{closed}");

    // Read back: read_forge and forge_read take its number or id.
    let read = call(&s, "read_forge", json!({ "block": "#1" })).await;
    assert_eq!(read["native"]["issue"]["id"], json!(id), "{read}");
    assert!(read["text"].as_str().unwrap().contains("[2] Jake's agent on geek: fixed"), "{read}");
    assert!(read.get("block").is_none(), "{read}");
    let read = call(&s, "forge_read", json!({ "kind": "issue", "item": id })).await;
    assert_eq!(read["comments"].as_array().map(Vec::len), Some(2), "{read}");
    let listed = call(&s, "forge_read", json!({ "kind": "native_issues", "state": "all" })).await;
    assert!(listed["summary"].as_str().unwrap().contains("#1 [closed, completed] \"The canary fails\""), "{listed}");

    // GitHub stays a draft a person sends; a native issue isn't drafted.
    let drafted = call(&s, "forge_draft", json!({ "kind": "comment", "item": "acme/app#7", "body": "lgtm" })).await;
    assert_eq!(drafted["draft"]["state"], "waiting", "{drafted}");
    assert!(drafted["summary"].as_str().unwrap().contains("waits for a person to send"), "{drafted}");
    for (tool, args) in [
        ("forge_draft", json!({ "kind": "comment", "item": "#1", "body": "lgtm" })),
        ("draft", json!({ "kind": "comment", "block": id, "body": "lgtm" })),
    ] {
        let why = refused(&s, tool, args).await;
        assert!(why.contains("issue_write writes to them at once"), "{tool}: {why}");
    }

    // No project: the linked repos are the current project's, not the personal one's.
    let repos = call(&s, "list", json!({ "kind": "linked_repos" })).await;
    let said = repos["summary"].as_str().unwrap();
    assert!(said.contains("acme/app (private)") && said.contains("Project"), "{repos}");

    // Linking the repo of a clone no project links yet: control's default, said so.
    let new = d.sessions.join("new");
    std::fs::create_dir_all(&new).unwrap();
    for args in [&["init", "-q"][..], &["remote", "add", "origin", "git@github.com:acme/new.git"]] {
        assert!(Command::new("git").arg("-C").arg(&new).args(args).status().unwrap().success());
    }
    let pane2 = call(&s0, "run", json!({ "cwd": new })).await["pane"].as_u64().unwrap();
    let s2 = bridge_in(&d, Client::named("claude-code"), Some(pane2)).await;
    let linked = call(&s2, "link_repo", json!({ "kind": "link", "repo": "acme/new" })).await;
    let said = linked["summary"].as_str().unwrap();
    assert!(said.starts_with("Linked acme/new") && said.contains("control's default"), "{linked}");
    let refused_list = refused(&s2, "list", json!({ "kind": "linked_repos" })).await;
    assert!(refused_list.contains("linked to none"), "{refused_list}");
    s2.cancel().await.unwrap();

    let calls = fake.calls.lock().unwrap().clone();
    let at: Vec<&str> = calls.iter().map(|(a, _, _)| a.as_str()).collect();
    assert!(at.contains(&"POST /api/projects/prj_1/repos"), "linked to the default: {at:?}");
    assert!(at.contains(&"GET /api/projects/prj_1/repos"), "the current project's repos: {at:?}");
    assert!(!at.iter().any(|a| a.contains("/projects/personal/")), "{at:?}");
    assert!(at.contains(&"GET /api/daemon/issue-home?repo=acme%2Fapp"), "the pane's clone: {at:?}");
    assert!(at.contains(&"GET /api/daemon/projects/prj_1/issues/1"), "{at:?}");
    assert!(at.contains(&format!("POST /api/daemon/chat/rooms/{id}/messages").as_str()), "{at:?}");
    let close = calls.iter().rposition(|(a, _, _)| a.starts_with("PATCH ")).unwrap();
    // What it went with for the issue's open ask goes with the close.
    let closed = json!({ "state": "closed", "reason": "completed", "picked": "Keep both" });
    assert_eq!(calls[close].2, closed, "{:?}", calls[close]);
    let comment = calls.iter().rposition(|(a, _, _)| a.ends_with("/messages") && a.starts_with("POST ")).unwrap();
    assert!(close < comment, "closed, then commented: {at:?}");
    let ops: Vec<&Value> =
        calls.iter().filter(|(a, _, _)| a == "POST /api/forge/ops").map(|(_, _, b)| &b["op"]).collect();
    assert_eq!(ops, [&json!("draft.create")], "one draft, no send");
    let mine: Vec<&(String, String, Value)> =
        calls.iter().filter(|(a, _, _)| a.contains("/api/daemon/issue") || a.contains("/projects/")).collect();
    assert!(mine.iter().all(|(_, auth, _)| auth.starts_with(&format!("v2 {} ", keys.id()))), "{mine:?}");
    s.cancel().await.unwrap();
    s0.cancel().await.unwrap();
}

/// Arugula projects RFC: every tool that picks a project asks the one
/// resolver, so each sends control its session's project (set from the
/// session's menu here) with the clone's repo beside it, for an older
/// control. What each does after that answer isn't this test's.
#[tokio::test(flavor = "multi_thread")]
async fn every_tool_that_picks_a_project_sends_the_sessions() {
    use futures_util::SinkExt;
    let d = Daemon::child_with(&[]);
    let keys = arugula_e2e::DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let fake = FakeNative::default();
    let url = fake_native(fake.clone()).await;
    let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
    let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();

    // A pane in a clone of acme/app, in a session the owner put in prj_2.
    let dir = d.sessions.join("app");
    std::fs::create_dir_all(&dir).unwrap();
    for args in [&["init", "-q"][..], &["remote", "add", "origin", "git@github.com:acme/app.git"]] {
        assert!(Command::new("git").arg("-C").arg(&dir).args(args).status().unwrap().success());
    }
    let s0 = bridge(&d, Client::named("claude-code")).await;
    let pane = call(&s0, "run", json!({ "cwd": dir })).await["pane"].as_u64().unwrap();
    let session = d.get("/api/panes").as_array().unwrap().iter().find(|p| p["id"] == pane).unwrap()["session"].clone();
    let (mut ws, _) = tokio_tungstenite::connect_async(d.ws("/ws")).await.unwrap();
    let set = json!({ "op": "set_session_project", "session": session, "project": { "id": "prj_2", "name": "Two" } });
    let msg = json!({ "type": "intent", "id": 1, "intent": set });
    ws.send(tokio_tungstenite::tungstenite::Message::Text(msg.to_string().into())).await.unwrap();
    let in_it = || {
        d.get("/api/panes").as_array().unwrap().iter().any(|p| p["id"] == pane && p["session_project"]["id"] == "prj_2")
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while !in_it() {
        assert!(std::time::Instant::now() < deadline, "the session never went in prj_2");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let s = bridge_in(&d, Client::named("claude-code"), Some(pane)).await;
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while call(&s, "capabilities", json!({})).await["control"]["threads"]["live"] != true {
        assert!(std::time::Instant::now() < deadline, "never joined");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let sent = "GET /api/daemon/issue-home?session_project=prj_2&repo=acme%2Fapp";
    let asked = |from: usize| fake.calls.lock().unwrap()[from..].iter().any(|(at, _, _)| at == sent);

    let agent =
        json!({ "agent": "acp", "command": format!("python3 {}", agentd::fake()), "prompt": "hi", "issue": "#1" });
    for (tool, args) in [
        ("forge_read", json!({ "kind": "native_issues" })),
        ("forge_read", json!({ "kind": "items" })),
        ("issue_write", json!({ "kind": "create", "title": "t" })),
        ("session_start", json!({ "issue": "#1" })),
        ("tracker_write", json!({ "kind": "comment", "item": "ARUGU-7", "text": "done" })),
        ("link", json!({ "add": [{ "from": "#1", "to": "#2" }] })),
        ("doc", json!({ "kind": "new", "title": "Plan", "sections": [{ "heading": "Why", "intent": "why" }] })),
        ("start_agent", agent),
    ] {
        let from = fake.calls.lock().unwrap().len();
        let _ = call_raw(&s, tool, args.clone()).await;
        assert!(asked(from), "{tool} {args}: {:?}", &fake.calls.lock().unwrap()[from..]);
    }
    s.cancel().await.unwrap();
    s0.cancel().await.unwrap();
}

/// Arugula inversion: a session's card is read when asked, not copied
/// when a pane opens, so one set after the pane opened is its `on_issue`
/// and `list`'s card and project; taken away, it goes from both. A `run`
/// naming a project and issue opens its session on them.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_set_after_a_pane_opened_is_its_card() {
    use futures_util::SinkExt;
    let d = Daemon::child_with(&[]);
    let s = bridge(&d, Client::named("claude-code")).await;
    let pane = call(&s, "run", json!({})).await["pane"].as_u64().unwrap();
    let of = |pane: u64| d.get("/api/panes").as_array().unwrap().iter().find(|p| p["id"] == pane).unwrap().clone();
    let session = of(pane)["session"].clone();
    assert!(of(pane).get("on_issue").is_none(), "{}", of(pane));

    let (mut ws, _) = tokio_tungstenite::connect_async(d.ws("/ws")).await.unwrap();
    let mut set = async |work: Value| {
        let intent = json!({ "op": "set_session_work", "session": session, "work": work, "project_name": "Acme" });
        let msg = json!({ "type": "intent", "id": 1, "intent": intent });
        ws.send(tokio_tungstenite::tungstenite::Message::Text(msg.to_string().into())).await.unwrap();
    };
    let until = async |what: &str, done: &dyn Fn(&Value) -> bool| {
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while !done(&of(pane)) {
            assert!(std::time::Instant::now() < deadline, "{what}: {}", of(pane));
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    set(json!({ "project": "prj_0123abcd", "item": "#982" })).await;
    until("the card never showed", &|p| p["on_issue"]["issue"] == "#982").await;
    let p = of(pane);
    assert_eq!(p["on_issue"], json!({ "issue": "#982", "project": "prj_0123abcd" }));
    assert_eq!(p["session_project"], json!({ "id": "prj_0123abcd", "name": "Acme" }), "its project is the card's");
    let listed = call(&s, "list", json!({})).await;
    let row = listed["panes"].as_array().unwrap().iter().find(|p| p["pane"] == pane).unwrap().clone();
    assert_eq!((&row["project"], &row["card"]), (&json!("prj_0123abcd"), &json!("#982")), "{row}");

    set(Value::Null).await;
    until("the card never went", &|p| p.get("on_issue").is_none()).await;
    let listed = call(&s, "list", json!({})).await;
    let row = listed["panes"].as_array().unwrap().iter().find(|p| p["pane"] == pane).unwrap().clone();
    assert_eq!((&row["project"], row.get("card")), (&json!("prj_0123abcd"), None), "the project stays: {row}");

    // Typed on `run`: a new session, on its card from the start.
    let other = d.post("/api/run", json!({ "session": "carded", "project": "prj_4567cdef", "issue": "#7" }));
    let p = of(other["pane"].as_u64().unwrap());
    assert_eq!(p["on_issue"], json!({ "issue": "#7", "project": "prj_4567cdef" }), "{p}");
    s.cancel().await.unwrap();
}

/// A fake control's platform for M216's runs: project `prj_1` with one
/// hosted box (`hw_1`, machine `dev_1`), the machine's run grants (off
/// until `granted`), and the runs started, each of which runs on its own
/// a moment later (`running` in pane 3, then `succeeded`, exit 0) with a
/// kept log. Every call as it came: method and path, its signature, its
/// body.
#[derive(Clone, Default)]
struct FakeRuns {
    granted: Arc<std::sync::atomic::AtomicBool>,
    /// The first wait is refused for too many open (429).
    busy_once: Arc<std::sync::atomic::AtomicBool>,
    runs: Arc<std::sync::Mutex<Vec<Value>>>,
    calls: Arc<std::sync::Mutex<Vec<(String, String, Value)>>>,
}

const RUN_LOG: &str = "running 3 tests\ntest result: ok. 3 passed\n";

async fn fake_runs(f: FakeRuns) -> String {
    use axum::{
        Json, Router,
        extract::{Request, State},
        http::StatusCode,
        response::{IntoResponse, Response},
        routing::{get, post},
    };
    fn event(seq: u64, to: &str, detail: Value) -> Value {
        json!({ "seq": seq, "from": null, "to": to, "at": seq, "detail": detail, "daemon": "dev_1" })
    }
    async fn any(State(f): State<FakeRuns>, req: Request) -> Response {
        let (method, at) = (req.method().to_string(), req.uri().to_string());
        let auth = req.headers().get("x-arugula-auth").and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
        let bytes = axum::body::to_bytes(req.into_body(), 1 << 20).await.unwrap();
        let b: Value = serde_json::from_slice(&bytes).unwrap_or_default();
        f.calls.lock().unwrap().push((format!("{method} {at}"), auth, b.clone()));
        let (path, q) = at.split_once('?').unwrap_or((&at, ""));
        let q: std::collections::HashMap<String, String> =
            url::form_urlencoded::parse(q.as_bytes()).into_owned().collect();
        let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let ungranted = |power: &str| {
            let why = format!(
                "geek-box has no {power} grant over acme: its owner gives it with `arugula grants add geek-box {power} --project prj_1`, or turns on geek-box for acme under Settings, Agents and runs, on your machines page"
            );
            (StatusCode::FORBIDDEN, Json(json!({ "error": why, "reason": "agent_ungranted" }))).into_response()
        };
        let granted = f.granted.load(Ordering::SeqCst);
        let find = |id: &str| f.runs.lock().unwrap().iter().find(|r| r["id"] == id).cloned();
        match (method.as_str(), segs.as_slice()) {
            ("GET", ["api", "daemon", "runs", "reach"]) => {
                let projects = if granted {
                    json!([{ "id": "prj_1", "name": "acme", "powers": ["runs.read", "runs.start"] }])
                } else {
                    json!([])
                };
                Json(json!({ "projects": projects })).into_response()
            }
            ("POST", ["api", "daemon", "projects", "prj_1", "runs"]) => {
                if !granted {
                    return ungranted(if b["spec"].is_null() { "runs.command" } else { "runs.start" });
                }
                let argv: Vec<String> = serde_json::from_value(b["argv"].clone()).unwrap_or_default();
                let op = arugula_e2e::run::Op { argv, ..Default::default() }.encode("dev_1");
                let id = format!("run_{:032x}", f.runs.lock().unwrap().len() + 1);
                let run = json!({
                    "id": id, "project": "prj_1", "workspace": "hw_1", "trigger": "manual",
                    "source": { "by": "a1", "agent": "m1" }, "op": op, "op_hash": "h", "daemon": "dev_1",
                    "state": "pending", "started_by": "a1", "started_by_agent": "m1", "grant": "pgr_1",
                    "last_seq": 1, "created_at": 1, "events": [event(1, "pending", json!({}))],
                });
                f.runs.lock().unwrap().push(run.clone());
                // It runs on its box a moment later, then succeeds.
                let runs = f.runs.clone();
                tokio::spawn(async move {
                    for (seq, to, detail) in
                        [(2, "running", json!({ "pane": 3 })), (3, "succeeded", json!({ "exit": 0 }))]
                    {
                        tokio::time::sleep(Duration::from_millis(1500)).await;
                        let mut all = runs.lock().unwrap();
                        let r = all.iter_mut().find(|r| r["id"] == id).unwrap();
                        r["state"] = json!(to);
                        r["last_seq"] = json!(seq);
                        r["events"].as_array_mut().unwrap().push(event(seq, to, detail));
                        if to == "succeeded" {
                            r["exit_code"] = json!(0);
                            r["pane"] = json!(3);
                        }
                    }
                });
                (StatusCode::CREATED, Json(run)).into_response()
            }
            ("GET", ["api", "daemon", "projects", "prj_1", "runs"]) => {
                if !granted {
                    return ungranted("runs.read");
                }
                Json(json!({ "project": "prj_1", "runs": f.runs.lock().unwrap().clone() })).into_response()
            }
            ("GET", ["api", "daemon", "runs", id]) => {
                if !granted {
                    return ungranted("runs.read");
                }
                // Answered once it has an event after `since`, or ended,
                // or `wait` passed.
                let since: Option<u64> = q.get("since").and_then(|s| s.parse().ok());
                let wait = Duration::from_secs(q.get("wait").and_then(|s| s.parse().ok()).unwrap_or(0));
                if since.is_some() && f.busy_once.swap(false, Ordering::SeqCst) {
                    let why = "at most 8 waits on runs at once: try again when one ends";
                    return (StatusCode::TOO_MANY_REQUESTS, Json(json!({ "error": why }))).into_response();
                }
                let until = std::time::Instant::now() + wait;
                loop {
                    let Some(r) = find(id) else {
                        return (StatusCode::NOT_FOUND, Json(json!({ "error": "no such run" }))).into_response();
                    };
                    let moved = since.is_none_or(|s| r["last_seq"].as_u64().unwrap() > s) || r["state"] == "succeeded";
                    if moved || std::time::Instant::now() >= until {
                        return Json(r).into_response();
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
            ("GET", ["api", "daemon", "runs", id, "log"]) => {
                if !granted {
                    return ungranted("runs.read");
                }
                let Some(r) = find(id) else {
                    return (StatusCode::NOT_FOUND, Json(json!({ "error": "no such run" }))).into_response();
                };
                let max: usize = q.get("max").and_then(|s| s.parse().ok()).unwrap_or(65536);
                let ended = r["state"] == "succeeded";
                let kept = if ended { RUN_LOG } else { "" };
                let offset: usize = match q.get("tail").map(String::as_str) {
                    Some("true") => kept.len().saturating_sub(max),
                    _ => q.get("offset").and_then(|s| s.parse().ok()).unwrap_or(0),
                };
                let text = &kept[offset.min(kept.len())..(offset + max).min(kept.len())];
                Json(json!({ "run": id, "kept": true, "text": text, "offset": offset,
                    "next_offset": offset + text.len(), "end": ended && offset + text.len() == kept.len(), "note": null }))
                .into_response()
            }
            _ => (StatusCode::NOT_FOUND, Json(json!({ "error": format!("no route {method} {path}") }))).into_response(),
        }
    }
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .fallback(any)
        .with_state(f);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// M216's done-when, against a fake platform: an agent starts a run on a
/// project's hosted box, waits for it to end, and reads its log, each call
/// signed as this machine. Before its owner grants it, it's refused saying
/// how, and capabilities says the run tools aren't live.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_starts_a_run_waits_for_it_and_reads_its_log() {
    let d = Daemon::child_with(&[]);
    let keys = arugula_e2e::DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let fake = FakeRuns::default();
    let url = fake_runs(fake.clone()).await;
    let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
    let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();
    let s = bridge(&d, Client::named("claude-code")).await;

    let tools = s.list_all_tools().await.unwrap();
    for t in ["start_run", "read_run"] {
        assert!(tools.iter().any(|x| x.name == t), "{t} is listed");
    }
    // Once the daemon has read control.json: joined, with no run grant.
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        let c = call(&s, "capabilities", json!({})).await;
        assert_eq!(c["control"]["runs"]["live"], false, "{c}");
        if c["control"]["runs"]["note"].as_str().unwrap().contains("runs.start") {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "never joined: {c}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    let start = json!({ "project": "prj_1", "command": ["just", "test"], "box": "dev" });
    let why = refused(&s, "start_run", start.clone()).await;
    assert!(why.contains("arugula grants add geek-box runs.command --project prj_1"), "{why}");
    let why = refused(&s, "start_run", json!({ "project": "prj_1", "spec": "nightly" })).await;
    assert!(why.contains("arugula grants add geek-box runs.start --project prj_1"), "{why}");
    assert!(refused(&s, "start_run", json!({ "project": "acme", "command": ["x"] })).await.contains("prj_"));
    let both = json!({ "project": "prj_1", "command": ["x"], "instruction": "y" });
    assert!(refused(&s, "start_run", both).await.contains("one of them"));

    fake.granted.store(true, Ordering::SeqCst);
    let c = call(&s, "capabilities", json!({})).await;
    assert_eq!(c["control"]["runs"]["live"], true, "{c}");
    assert_eq!(c["control"]["runs"]["projects"][0]["id"], "prj_1", "{c}");

    let started = call(&s, "start_run", start).await;
    let id = started["run"]["id"].as_str().unwrap().to_owned();
    let summary = started["summary"].as_str().unwrap();
    assert!(summary.contains(&format!("Started {id} [pending] `just test` on hw_1")), "{summary}");
    assert!(summary.contains("started by a1's agent on m1"), "{summary}");

    let why = refused(&s, "wait", json!({ "run": id, "until": "idle" })).await;
    assert!(why.contains("until it ends"), "{why}");
    // Too many waits open on the platform: it backs off and asks again.
    fake.busy_once.store(true, Ordering::SeqCst);
    let waited = call(&s, "wait", json!({ "run": id, "until": "command_end", "timeout": 30 })).await;
    assert_eq!(waited["state"], "succeeded", "{waited}");
    let summary = waited["summary"].as_str().unwrap();
    assert!(summary.contains("[succeeded, exit 0]") && summary.contains("3 passed"), "{summary}");

    let read = call(&s, "read_run", json!({ "run": id, "offset": 16 })).await;
    assert_eq!(read["log"]["text"], &RUN_LOG[16..], "paged by offset: {read}");
    let summary = read["summary"].as_str().unwrap();
    assert!(summary.contains("[2] running in pane %3") && summary.contains("[3] succeeded, exit 0"), "{summary}");
    let page = call(&s, "read_run", json!({ "run": id, "max_chars": 10 })).await;
    assert_eq!((&page["log"]["text"], &page["log"]["next_offset"]), (&json!("running 3 "), &json!(10)));
    let listed = call(&s, "read_run", json!({ "project": "prj_1" })).await;
    assert!(listed["summary"].as_str().unwrap().contains(&format!("{id} [succeeded, exit 0]")), "{listed}");

    let calls = fake.calls.lock().unwrap().clone();
    let post = calls.iter().find(|(a, _, _)| a == "POST /api/daemon/projects/prj_1/runs").unwrap();
    assert_eq!(post.2, json!({ "argv": ["just", "test"], "workspace": "dev" }));
    let at: Vec<&str> = calls.iter().map(|(a, _, _)| a.as_str()).collect();
    assert!(at.iter().any(|a| a.starts_with(&format!("GET /api/daemon/runs/{id}?since="))), "long-polled: {at:?}");
    assert!(at.contains(&format!("GET /api/daemon/runs/{id}/log?offset=16&max=16000").as_str()), "{at:?}");
    assert!(at.contains(&format!("GET /api/daemon/runs/{id}/log?tail=true&max=16000").as_str()), "the tail: {at:?}");
    assert!(!fake.busy_once.load(Ordering::SeqCst), "a wait was refused once, and asked again");
    let mine: Vec<_> = calls.iter().filter(|(a, _, _)| a.contains("/api/daemon/")).collect();
    assert!(mine.iter().all(|(_, auth, _)| auth.starts_with(&format!("v2 {} ", keys.id()))), "{mine:?}");
    s.cancel().await.unwrap();
}

/// M184: a tool call another machine sends for its agent (a hosted
/// workspace's machine, driven by a project person's laptop) runs here as
/// the owner's would, naming the caller as who started it; a read-only
/// caller there stays read only here; an agent block's turn is prompted
/// and interrupted.
#[tokio::test(flavor = "multi_thread")]
async fn a_machines_forwarded_call_runs_here() {
    let d = Daemon::child();
    let call_here = |tool: &str, arguments: Value, read_only: bool| {
        d.post(
            "/api/mcp/call",
            json!({ "tool": tool, "arguments": arguments, "client": "claude-code via laptop", "read_only": read_only }),
        )
    };
    let v = call_here("run", json!({ "command": "echo forwarded-$((6*7))", "wait": true }), false);
    assert_ne!(v["isError"], true, "{v}");
    let out = &v["structuredContent"];
    assert_eq!(out["exit"], 0, "{v}");
    assert!(out.to_string().contains("forwarded-42"), "{v}");
    let pane = out["pane"].as_u64().unwrap();
    let panes = d.get("/api/panes");
    assert!(panes.to_string().contains("mcp:claude-code via laptop"), "started by the caller: {panes}");

    let v = call_here("run", json!({ "command": "true" }), true);
    assert_eq!(v["isError"], true, "a read-only caller can't run: {v}");
    let v = call_here("read_output", json!({ "pane": pane }), true);
    assert_ne!(v["isError"], true, "{v}");

    let b = d.open("hello");
    d.wait(b, "idle");
    let v = call_here("prompt_agent", json!({ "pane": b, "text": "recall" }), false);
    assert_eq!(v["structuredContent"]["result"], "done", "{v}");
    let v = call_here("machine_read", json!({ "kind": "cancel", "pane": b }), false);
    assert_ne!(v["isError"], true, "{v}");
    let v = call_here("machine_read", json!({ "kind": "cancel", "pane": pane }), false);
    assert_eq!(v["isError"], true, "a terminal isn't an agent block: {v}");
}

/// A fake control's deploy routes for a machine's agents (M218's): one
/// project, refused until the owner gives `deploys.plan`, and every path
/// asked, so the test can tell nothing tried to approve.
#[derive(Clone, Default)]
struct FakeDeploys {
    granted: Arc<std::sync::atomic::AtomicBool>,
    /// An owner approved it: reads say so from then on (DK5's wait).
    decided: Arc<std::sync::atomic::AtomicBool>,
    asked: Arc<std::sync::Mutex<Vec<(String, Value)>>>,
}

const DEP: &str = "dep_0123456789abcdef0123456789abcdef";

fn fake_deploy(state: &str) -> Value {
    json!({ "id": DEP, "state": state, "environment": { "id": "env_1", "name": "production" },
        "source": { "kind": "commit", "ref": "ab".repeat(20), "where": "acme/app" }, "roll_back": null,
        "plan": "cd".repeat(32), "plan_text": "deploy fake to production\ncommit\n", "may_approve": false,
        "events": [{ "seq": 1, "kind": "planned", "by": "a1's agent on test" }], "approvals": [] })
}

async fn fake_deploys(f: FakeDeploys) -> String {
    use axum::{
        Json, Router,
        extract::{Request, State},
        http::StatusCode,
        response::IntoResponse,
        routing::{get, post},
    };
    async fn any(State(f): State<FakeDeploys>, req: Request) -> axum::response::Response {
        let path = format!("{} {}", req.method(), req.uri().path());
        let body: Value = axum::body::to_bytes(req.into_body(), 1 << 16)
            .await
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        f.asked.lock().unwrap().push((path.clone(), body));
        if !f.granted.load(std::sync::atomic::Ordering::SeqCst) {
            let why = "test has no deploys.plan grant over that project: its owner gives it with `arugula grants add test deploys.plan --project acme`";
            return (StatusCode::FORBIDDEN, Json(json!({ "error": why, "reason": "agent_ungranted" }))).into_response();
        }
        match path.as_str() {
            "POST /api/daemon/projects/prj_0a/deploys" => Json(fake_deploy("planned")).into_response(),
            p if p == format!("POST /api/daemon/deploys/{DEP}/request") => Json(fake_deploy("pending")).into_response(),
            p if p == format!("GET /api/daemon/deploys/{DEP}") => {
                if f.decided.load(std::sync::atomic::Ordering::SeqCst) {
                    let mut d = fake_deploy("approved");
                    d["approvals"] = json!([{ "decision": "once", "name": "a1", "device_name": "" }]);
                    Json(d).into_response()
                } else {
                    Json(fake_deploy("pending")).into_response()
                }
            }
            _ => (StatusCode::NOT_FOUND, Json(json!({ "error": "no such route" }))).into_response(),
        }
    }
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .fallback(any)
        .with_state(f);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// M252: an agent plans a deploy and asks for its approval through control,
/// signed as this machine, under its owner's `deploys.plan` grant; refused
/// without it, saying approving is the owner's. No tool approves, and
/// nothing it does asks control to.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_plans_a_deploy_and_asks_and_never_approves() {
    let fake = FakeDeploys::default();
    let url = fake_deploys(fake.clone()).await;
    let d = Daemon::child_with(&[]);
    let s = bridge(&d, Client::named("claude-code")).await;
    let tools = s.list_all_tools().await.unwrap();
    let plan = tools.iter().find(|t| t.name == "plan_deploy").expect("plan_deploy is listed");
    let says = plan.description.as_deref().unwrap_or_default();
    assert!(says.contains("never approve") && says.contains("an owner approves"), "{says}");
    assert!(!tools.iter().any(|t| t.name.contains("approve") || t.name.contains("deny")), "no tool approves");

    let args =
        json!({ "project": "prj_0a", "environment": "production", "commit": "AB".repeat(20), "repo": "acme/app" });
    let said = refused(&s, "plan_deploy", args.clone()).await;
    assert!(said.contains("hasn't joined Arugula cloud"), "{said}");
    let said = refused(
        &s,
        "plan_deploy",
        json!({ "project": "prj_0a", "environment": "production", "commit": "abc", "repo": "acme/app" }),
    )
    .await;
    assert!(said.contains("40-hex"), "{said}");

    let keys = arugula_e2e::DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
    let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();
    // Until the owner gives deploys.plan: refused, saying so.
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let said = loop {
        let said = refused(&s, "plan_deploy", args.clone()).await;
        if !said.contains("hasn't joined") {
            break said;
        }
        assert!(std::time::Instant::now() < deadline, "never joined: {said}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert!(said.contains("no deploys.plan grant") && said.contains("approving stays theirs"), "{said}");

    fake.granted.store(true, std::sync::atomic::Ordering::SeqCst);
    let p = call(&s, "plan_deploy", args).await;
    assert_eq!(p["deploy"]["state"], "pending", "planned and asked: {p}");
    let summary = p["summary"].as_str().unwrap();
    assert!(summary.contains("deploy fake to production") && summary.contains("you can't"), "{summary}");
    let r = call(&s, "read_deploy", json!({ "id": DEP })).await;
    assert!(r["summary"].as_str().unwrap().contains("waiting for an owner's approval"), "{r}");
    let why = refused(&s, "read_deploy", json!({ "id": "dep_1" })).await;
    assert!(why.contains("dep_ and 32 hex"), "{why}");

    let asked = fake.asked.lock().unwrap().clone();
    let paths: Vec<&str> = asked.iter().map(|(p, _)| p.as_str()).filter(|p| p.contains("deploy")).collect();
    let plan = "POST /api/daemon/projects/prj_0a/deploys";
    let request = format!("POST /api/daemon/deploys/{DEP}/request");
    let read = format!("GET /api/daemon/deploys/{DEP}");
    assert_eq!(paths, [plan, plan, request.as_str(), read.as_str()], "{asked:?}");
    let body = &asked.iter().rfind(|(p, _)| p == plan).unwrap().1;
    assert_eq!(
        body,
        &json!({ "environment": "production", "roll_back": false,
            "source": { "kind": "commit", "ref": "ab".repeat(20), "where": "acme/app" } })
    );
    assert!(!asked.iter().any(|(p, _)| p.contains("approve") || p.contains("deny")), "{asked:?}");

    // DK5: until decided waits while it's pending, says still waiting at its
    // timeout, and returns once an owner has decided.
    let r = call(&s, "read_deploy", json!({ "id": DEP, "until": "decided", "timeout": 1 })).await;
    assert_eq!(r["state"], "still waiting", "{r}");
    assert!(r["summary"].as_str().unwrap().contains("call read_deploy with until: decided again"), "{r}");
    let f = fake.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(4)).await;
        f.decided.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    let started = std::time::Instant::now();
    let r = call(&s, "read_deploy", json!({ "id": DEP, "until": "decided", "timeout": 60 })).await;
    assert_eq!((&r["state"], &r["deploy"]["state"]), (&json!("approved"), &json!("approved")), "{r}");
    assert!(r["summary"].as_str().unwrap().contains("Approved by a1 with a passkey"), "{r}");
    assert!(started.elapsed() < Duration::from_secs(30), "returned once decided: {:?}", started.elapsed());
    s.cancel().await.unwrap();
    drop(d);
}

/// A fake control's platform for the status board's tools: project `prj_1`
/// with one board (`brd_1`: four lanes, a row `row_1` at rev 2 in Next and
/// two in Done), answering a write to the row's note at another rev with 409, and a
/// repoint of a row it didn't add with 403 as the platform does. Every call as it came:
/// method and path, its body.
#[cfg(feature = "labs")]
#[derive(Clone, Default)]
struct FakeBoards {
    calls: Arc<std::sync::Mutex<Vec<(String, Value)>>>,
}

#[cfg(feature = "labs")]
async fn fake_boards(f: FakeBoards) -> String {
    use axum::{
        Json, Router,
        extract::{Request, State},
        http::StatusCode,
        response::{IntoResponse, Response},
        routing::{get, post},
    };
    fn view() -> Value {
        let lane = |id: &str, title: &str, rows: Value| json!({ "id": format!("lane_{id}"), "rev": 0, "title": title, "kind": "lane", "rows": rows });
        let native = |n: u64| json!({ "state": "open", "kind": "native", "number": n, "title": "" });
        json!({
            "board": { "id": "brd_1", "project": "prj_1", "title": "Launch", "created_by": "a1",
                       "created_at": 1, "updated_at": 1, "progress": { "done": 2, "total": 3, "proven": 1 } },
            "groups": [{ "id": "zon_1", "rev": 1, "title": "Phase 1", "progress": { "done": 0, "total": 1 } },
                       { "id": "zon_2", "rev": 1, "title": "Phase 2", "progress": { "done": 0, "total": 0 } }],
            "zones": [
                lane("next", "Next", json!([{
                    "id": "row_1", "rev": 2, "pointer": { "kind": "issue", "id": "iss_0123456789abcdef" },
                    "note": "fix login", "status": "none", "lane": "next", "attachments": [], "group": "zon_1",
                    "live": native(12), "created_at": 1, "updated_at": 1 }])),
                lane("doing", "Doing", json!([])),
                lane("review", "Review", json!([])),
                lane("done", "Done", json!([
                    { "id": "row_3", "rev": 1, "pointer": { "kind": "issue", "id": "iss_aa11" },
                      "note": "CI on main", "status": "none", "lane": "done", "live": native(3),
                      "attachments": [{ "id": "att_1", "role": "proof",
                                        "pointer": { "kind": "link", "url": "https://ci.example.com/runs/42" } }],
                      "proof": { "by": "evidence", "pointer": { "kind": "link", "url": "https://ci.example.com/runs/42" } },
                      "created_at": 1, "updated_at": 1 },
                    { "id": "row_4", "rev": 1, "pointer": { "kind": "issue", "id": "iss_bb22" },
                      "note": "Nightly", "status": "none", "lane": "done", "attachments": [], "live": native(4),
                      "created_at": 1, "updated_at": 1 }])),
            ],
        })
    }
    async fn any(State(f): State<FakeBoards>, req: Request) -> Response {
        let (method, at) = (req.method().to_string(), req.uri().to_string());
        let bytes = axum::body::to_bytes(req.into_body(), 1 << 20).await.unwrap();
        let b: Value = serde_json::from_slice(&bytes).unwrap_or_default();
        f.calls.lock().unwrap().push((format!("{method} {at}"), b.clone()));
        let said = |status: StatusCode, said: &str, reason: &str| {
            (status, Json(json!({ "error": said, "reason": reason }))).into_response()
        };
        match (method.as_str(), at.split('?').next().unwrap_or_default()) {
            ("GET", "/api/daemon/issue-home") => Json(json!({ "project": "prj_1", "home": "native" })).into_response(),
            ("GET", "/api/daemon/projects/prj_1/boards") => Json(json!({ "project": "prj_1", "boards": [
                { "id": "brd_1", "project": "prj_1", "title": "Launch", "created_by": "a1", "created_at": 1,
                  "updated_at": 1 }] }))
            .into_response(),
            ("GET", "/api/daemon/boards/brd_1") => {
                let mut v = view();
                v["ready"] = json!(["row_1"]);
                Json(v).into_response()
            }
            ("POST", "/api/daemon/projects/prj_1/relations/batch") => Json(json!({
                "add": [{ "outcome": "added" }, { "outcome": "refused", "why": "that would make a cycle" }],
                "remove": [{ "outcome": "not_there" }] }))
            .into_response(),
            ("POST", "/api/daemon/projects/prj_1/boards" | "/api/daemon/boards/brd_1/close") => {
                let mut v = view();
                if b["title"].is_string() {
                    v["board"]["title"] = b["title"].clone();
                }
                v["board"]["created_by_agent"] = json!({ "machine": "m1", "machine_name": "geek" });
                Json(v).into_response()
            }
            ("POST", "/api/daemon/boards/brd_1/resolve") => {
                let items: Vec<Value> = b["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|i| match i.as_str().unwrap() {
                        "#30" => json!({ "item": "#30", "pointer": { "kind": "forge_item", "id": "fi_30" } }),
                        "#31" => json!({ "item": "#31", "pointer": { "kind": "forge_item", "id": "fi_31" } }),
                        "#12" => json!({ "item": "#12", "pointer": { "kind": "issue", "id": "iss_0123456789abcdef" } }),
                        other => json!({ "item": other, "why": format!("nothing is {other} in this project") }),
                    })
                    .collect();
                Json(json!({ "items": items })).into_response()
            }
            ("PUT", "/api/daemon/boards/brd_1/entries") => {
                if b["id"] == "row_1" && b["pointer"].is_object() {
                    return said(
                        StatusCode::FORBIDDEN,
                        "an agent repoints only the rows its own machine added: this one is someone else's",
                        "forbidden",
                    );
                }
                if b["id"].is_string() && b["note"].is_string() && b["rev"] != 2 {
                    return said(StatusCode::CONFLICT, "this entry is at rev 2 now: read the board again", "stale_rev");
                }
                let mut v = view();
                if b["entry"] == "row" && b["pointer"]["id"] == "fi_30" {
                    v["zones"][0]["rows"].as_array_mut().unwrap().push(json!({
                        "id": "row_2", "rev": 1, "pointer": b["pointer"], "note": "", "group": b["zone"],
                        "status": "none", "lane": "next", "attachments": [],
                        "live": { "state": "open", "kind": "issue", "repo": "acme/app", "number": 30, "title": "" },
                        "agent": { "machine": "m1", "machine_name": "geek" }, "created_at": 2, "updated_at": 2 }));
                }
                if b["entry"] == "row" && b["pointer"]["id"] == "fi_31" {
                    // A PR that names the issue of row_1 goes to that row.
                    v["zones"][0]["rows"][0]["attachments"] = json!([{ "id": "att_9", "role": "work",
                        "pointer": b["pointer"], "live": { "state": "open", "kind": "pr", "repo": "acme/app", "number": 31, "title": "" } }]);
                }
                Json(v).into_response()
            }
            ("POST", "/api/daemon/boards/brd_1/rows/row_1/ask") => {
                let mut v = view();
                v["zones"][0]["rows"][0]["ask"] = json!({ "id": "ask_1", "who": "acc", "who_name": "Sam",
                    "question": b["question"], "options": b["options"], "asked_by": "geek", "raised": false,
                    "mine": false, "can_answer": false, "created_at": 2 });
                Json(v).into_response()
            }
            ("POST", "/api/daemon/boards/brd_1/attachments") => Json(view()).into_response(),
            ("POST", "/api/daemon/boards/brd_1/docs") => {
                let mut v = view();
                let title = b["pointer"]["title"].as_str().unwrap_or("The plan");
                v["docs"] = json!([{ "id": "bdc_1", "pointer": b["pointer"], "title": title, "added_by": "a1",
                                     "created_at": 2 }]);
                Json(v).into_response()
            }
            ("DELETE", "/api/daemon/boards/brd_1/docs/bdc_1") => Json(view()).into_response(),
            ("DELETE", "/api/daemon/boards/brd_1/attachments/att_1") => {
                said(StatusCode::FORBIDDEN, "an agent takes off only the attachments its own machine made", "forbidden")
            }
            ("POST", "/api/daemon/boards/brd_1/entries/row_1/move" | "/api/daemon/boards/brd_1/entries/zon_2/move") => {
                if b["zone"] == "lane_done" {
                    return said(StatusCode::BAD_REQUEST, "lanes follow the work: a lane is never set", "bad_request");
                }
                Json(view()).into_response()
            }
            ("DELETE", "/api/daemon/boards/brd_1/entries/zon_1") => said(
                StatusCode::FORBIDDEN,
                "an agent removes a group only when every row in it was added by its own machine",
                "forbidden",
            ),
            ("DELETE", "/api/daemon/boards/brd_1/entries/row_1") => {
                said(StatusCode::FORBIDDEN, "an agent removes only the rows its own machine added", "forbidden")
            }
            _ => said(StatusCode::NOT_FOUND, &format!("no route {method} {at}"), "not_found"),
        }
    }
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .fallback(any)
        .with_state(f);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// A fake control's platform that keeps what it is told, for planning a board
/// in one call: project `prj_1` with two open boards titled Launch, a closed
/// one titled Old, and `brd_9` once `create_board` makes it. It files an
/// issue as `iss_N`, N its number, and refuses a title that says `no grant`
/// as control does without the issues.write grant.
#[derive(Clone, Default)]
struct FakePlan {
    state: Arc<std::sync::Mutex<PlanState>>,
}

#[derive(Default)]
struct PlanState {
    made: bool,
    /// (id, title) in order.
    groups: Vec<(String, String)>,
    /// (the issue's number, its group's id).
    rows: Vec<(u64, Option<String>)>,
    /// The bodies of the issues filed; the first is #101.
    filed: Vec<Value>,
}

async fn fake_plan(f: FakePlan) -> String {
    use axum::{
        Json, Router,
        extract::{Request, State},
        http::StatusCode,
        response::{IntoResponse, Response},
        routing::{get, post},
    };
    fn board(id: &str, title: &str, closed: bool) -> Value {
        let mut b = json!({ "id": id, "project": "prj_1", "title": title, "created_by": "a1", "created_at": 1,
            "updated_at": 1, "progress": { "done": 0, "total": 0, "proven": 0 } });
        if closed {
            b["closed_at"] = json!(2);
        }
        b
    }
    fn view(s: &PlanState) -> Value {
        let rows: Vec<Value> = s
            .rows
            .iter()
            .enumerate()
            .map(|(i, (n, group))| {
                json!({ "id": format!("row_{}", i + 1), "rev": 1, "pointer": { "kind": "issue", "id": format!("iss_{n}") },
                    "note": "", "status": "none", "lane": "next", "attachments": [], "group": group,
                    "live": { "state": "open", "kind": "native", "number": n, "title": "" },
                    "created_at": 1, "updated_at": 1 })
            })
            .collect();
        let groups: Vec<Value> = s
            .groups
            .iter()
            .map(|(id, t)| json!({ "id": id, "rev": 1, "title": t, "progress": { "done": 0, "total": 0 } }))
            .collect();
        let lane = |id: &str, title: &str, rows: Vec<Value>| json!({ "id": format!("lane_{id}"), "rev": 0, "title": title, "kind": "lane", "rows": rows });
        json!({ "board": board("brd_9", "Epic", false), "groups": groups,
            "zones": [lane("next", "Next", rows), lane("doing", "Doing", vec![]), lane("review", "Review", vec![]),
                      lane("done", "Done", vec![])] })
    }
    async fn any(State(f): State<FakePlan>, req: Request) -> Response {
        let (method, at) = (req.method().to_string(), req.uri().to_string());
        let bytes = axum::body::to_bytes(req.into_body(), 1 << 20).await.unwrap();
        let b: Value = serde_json::from_slice(&bytes).unwrap_or_default();
        let mut s = f.state.lock().unwrap();
        let said = |status: StatusCode, said: &str| (status, Json(json!({ "error": said }))).into_response();
        match (method.as_str(), at.split('?').next().unwrap_or_default()) {
            ("GET", "/api/daemon/issue-home") => Json(json!({ "project": "prj_1", "home": "native" })).into_response(),
            ("GET", "/api/daemon/projects/prj_1/boards") => {
                let mut boards =
                    vec![board("brd_1", "Launch", false), board("brd_2", "Launch", false), board("brd_3", "Old", true)];
                if s.made {
                    boards.push(board("brd_9", "Epic", false));
                }
                Json(json!({ "project": "prj_1", "boards": boards })).into_response()
            }
            ("POST", "/api/daemon/projects/prj_1/boards") => {
                s.made = true;
                Json(view(&s)).into_response()
            }
            ("GET", "/api/daemon/boards/brd_9") => Json(view(&s)).into_response(),
            ("POST", "/api/daemon/projects/prj_1/issues") => {
                if b["title"].as_str().is_some_and(|t| t.contains("no grant")) {
                    return said(StatusCode::FORBIDDEN, "this machine has no issues.write grant over the project");
                }
                s.filed.push(b.clone());
                let n = 100 + s.filed.len() as u64;
                Json(json!({ "id": format!("iss_{n}"), "number": n, "state": "open", "title": b["title"] }))
                    .into_response()
            }
            ("POST", "/api/daemon/boards/brd_9/resolve") => {
                let items: Vec<Value> = b["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|i| match i.as_str().unwrap().strip_prefix('#').and_then(|n| n.parse::<u64>().ok()) {
                        Some(n) if n < 100 => {
                            json!({ "item": i, "pointer": { "kind": "issue", "id": format!("iss_{n}") } })
                        }
                        _ => json!({ "item": i, "why": format!("nothing is {i} in this project") }),
                    })
                    .collect();
                Json(json!({ "items": items })).into_response()
            }
            ("PUT", "/api/daemon/boards/brd_9/entries") => {
                if b["entry"] == "zone" {
                    let id = format!("zon_{}", s.groups.len() + 1);
                    s.groups.push((id, b["title"].as_str().unwrap().to_owned()));
                } else {
                    let n: u64 = b["pointer"]["id"].as_str().unwrap().trim_start_matches("iss_").parse().unwrap();
                    let known = s.groups.iter().any(|(id, _)| b["zone"].as_str() == Some(id));
                    if !b["zone"].is_null() && !known {
                        return said(StatusCode::BAD_REQUEST, "no such group");
                    }
                    s.rows.push((n, b["zone"].as_str().map(str::to_owned)));
                }
                Json(view(&s)).into_response()
            }
            _ => said(StatusCode::NOT_FOUND, &format!("no route {method} {at}")),
        }
    }
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .fallback(any)
        .with_state(f);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// A board is planned in one call (#548): `create_board` with two groups and
/// five items, two of them new issues, puts five rows in the right groups;
/// a group is addressed by the id `add_group` answered, a board by its title;
/// two open boards of one title are refused, both listed; a new issue that
/// control refuses fails alone.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_plans_a_board_in_one_call() {
    let d = Daemon::child_with(&[]);
    let keys = arugula_e2e::DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let fake = FakePlan::default();
    let url = fake_plan(fake.clone()).await;
    let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
    let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();
    let s = bridge(&d, Client::named("claude-code")).await;
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while call_raw(&s, "board_read", json!({ "project": "prj_1" })).await.is_error == Some(true) {
        assert!(std::time::Instant::now() < deadline, "never joined");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let rows = |fake: &FakePlan| fake.state.lock().unwrap().rows.clone();

    let made = call(
        &s,
        "board_write",
        json!({ "kind": "create_board", "project": "prj_1", "title": "Epic", "goal": "Ship it", "groups": [
            { "title": "Phase 1", "items": ["#12", { "title": "New A", "body": "why" }, "#13"] },
            { "title": "Phase 2", "items": [{ "title": "New B", "labels": ["bug"] }, "#14"] }] }),
    )
    .await;
    let said = made["summary"].as_str().unwrap();
    assert!(said.contains("Made a board") && said.contains("Groups: 2 added."), "{said}");
    assert!(said.contains("Items: 5 added.") && said.contains("New A\": filed #101, added"), "{said}");
    let (p1, p2) = (Some("zon_1".to_owned()), Some("zon_2".to_owned()));
    assert_eq!(rows(&fake), [(12, p1.clone()), (101, p1.clone()), (13, p1), (102, p2.clone()), (14, p2)], "{said}");
    let filed = fake.state.lock().unwrap().filed.clone();
    assert_eq!(filed[0], json!({ "title": "New A", "body": "why", "labels": [], "assignees": [] }));
    assert_eq!(filed[1]["labels"], json!(["bug"]));

    // The id add_group answers addresses the group; the board is named by its title.
    let group = call(&s, "board_write", json!({ "kind": "add_group", "board": "epic", "title": "Phase 3" })).await;
    let id = group["group"]["id"].as_str().unwrap().to_owned();
    assert_eq!(id, "zon_3", "{group}");
    assert!(group["summary"].as_str().unwrap().contains("zon_3"), "{group}");
    // One new issue control refuses, one it files: the first fails alone.
    let added = call(
        &s,
        "board_write",
        json!({ "kind": "add", "board": "Epic", "group": id, "items": [{ "title": "no grant" }, { "title": "New C" }] }),
    )
    .await;
    let said = added["summary"].as_str().unwrap();
    assert!(said.starts_with("Added: 1 failed, 1 added."), "{said}");
    assert!(said.contains("\"no grant\": failed, not filed, ") && said.contains("issues.write grant"), "{said}");
    assert_eq!(rows(&fake).last(), Some(&(103, Some("zon_3".to_owned()))), "{said}");

    let blank = call(&s, "board_write", json!({ "kind": "add", "board": "Epic", "items": [{ "title": " " }] })).await;
    assert!(blank["summary"].as_str().unwrap().contains("a new issue needs a title"), "{blank}");
    let many = vec![json!({ "title": "G" }); 21];
    let big = refused(&s, "board_write", json!({ "kind": "create_board", "title": "Big", "groups": many })).await;
    assert!(big.contains("up to 20 groups"), "{big}");
    assert_eq!(fake.state.lock().unwrap().filed.len(), 3, "a refused item files nothing");

    let two = refused(&s, "board_write", json!({ "kind": "add_group", "board": "launch", "title": "X" })).await;
    assert!(two.contains("\"Launch\" (brd_1) and \"Launch\" (brd_2)"), "{two}");
    let none = refused(&s, "board_read", json!({ "board": "Nope" })).await;
    assert!(none.contains("\"Launch\", \"Launch\", \"Epic\"") && !none.contains("Old"), "{none}");
    s.cancel().await.unwrap();
    drop(d);
}

/// The board tools (boards, step 3) are listed and work with no flag (boards
/// left Labs, native #191); board_read lists a project's boards and reads one as
/// lanes, rows and 72-column text, the JSON only when verbose; board_write
/// (#366) adds a batch of issues by their items, one failing without
/// stopping the rest, attaches a PR to the row of its issue, addresses rows by
/// item, writes a note unless its rev is stale, groups rows, asks, makes a
/// board and closes it, offers no old kind, and passes the platform's
/// refusals through, in answers of a few lines.
#[cfg(feature = "labs")]
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_reads_and_writes_a_board() {
    let d = Daemon::child_with(&[]);
    let keys = arugula_e2e::DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let fake = FakeBoards::default();
    let url = fake_boards(fake.clone()).await;
    let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
    let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();
    let s = bridge(&d, Client::named("claude-code")).await;

    let names = |tools: Vec<rmcp::model::Tool>| tools.into_iter().map(|t| t.name.to_string()).collect::<Vec<_>>();
    // The daemon takes a moment to join the fake control.
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while call_raw(&s, "board_read", json!({ "project": "prj_1" })).await.is_error == Some(true) {
        assert!(std::time::Instant::now() < deadline, "never joined");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let tools = s.list_all_tools().await.unwrap();
    assert!(names(tools.clone()).iter().any(|n| n == "board_read"));
    assert_eq!(
        kinds(&tools, "board_write"),
        [
            "add",
            "attach",
            "detach",
            "link_doc",
            "unlink_doc",
            "ask",
            "withdraw_ask",
            "note",
            "hold",
            "release_row",
            "release",
            "group",
            "drop",
            "add_group",
            "rename_group",
            "move_group",
            "delete_group",
            "create_board",
            "edit_board",
            "close_board",
            "reopen_board",
            "lead_board"
        ]
    );
    // show's board kind pins one beside the caller, by its id.
    assert!(kinds(&tools, "show").contains(&"board".to_owned()));
    let shown = call(&s, "show", json!({ "kind": "board", "board": "brd_1" })).await;
    assert!(shown["summary"].as_str().unwrap().contains("Showing board brd_1 in block %"), "{shown}");
    assert!(refused(&s, "show", json!({ "kind": "board", "board": "not a board" })).await.contains("brd_"));

    let listed = call(&s, "board_read", json!({ "project": "prj_1" })).await;
    assert!(listed.get("boards").is_none(), "the JSON only when verbose: {listed}");
    let listed = call(&s, "board_read", json!({ "project": "prj_1", "verbose": true })).await;
    assert_eq!(listed["boards"][0]["id"], "brd_1", "{listed}");
    assert!(listed["summary"].as_str().unwrap().contains("\"Launch\" (brd_1)"), "{listed}");

    let read = call(&s, "board_read", json!({ "board": "brd_1" })).await;
    assert!(read.get("zones").is_none(), "the JSON only when verbose: {read}");
    let text = read["summary"].as_str().unwrap();
    assert!(text.starts_with("\"Launch\" (brd_1): 2/3 done, 1 proven, 2 group(s)\n\"Launch\"\n"), "{text}");
    assert!(text.contains("In project prj_1."), "a bare brd_ id needs no project, and the answer names it: {text}");
    assert!(text.contains("# Phase 1"), "{text}");
    assert!(text.contains("Next") && text.contains("○ #12"), "rows by their items: {text}");
    assert!(text.lines().all(|l| l.chars().count() <= 72), "{text}");
    assert!(text.contains("[proven] CI on main") && text.contains("[not proven yet] Nightly"), "{text}");
    let full = call(&s, "board_read", json!({ "board": "brd_1", "verbose": true })).await;
    assert_eq!(full["zones"][0]["rows"][0]["rev"], 2, "{full}");
    assert_eq!(full["text"].as_str().unwrap().matches("Phase 1").count(), 1, "{full}");

    // A batch: #30 is added, #31 is a PR for #12's issue and is attached to it, #12 is there already and #99 isn't
    // anything: the others land, and the answer says which failed and why.
    let added = call(
        &s,
        "board_write",
        json!({ "kind": "add", "board": "brd_1", "items": ["#30", "#99", "#31", "#12"], "group": "phase 2" }),
    )
    .await;
    let said = added["summary"].as_str().unwrap();
    assert!(said.lines().count() <= 20 && added.get("zones").is_none(), "{added}");
    assert!(said.contains("#99: failed, nothing is #99 in this project"), "{said}");
    assert!(said.contains("#30: added, #30 ○ Next"), "{said}");
    assert!(said.contains("#31: attached to #12 (Next)"), "{said}");
    assert!(said.contains("#12: already on the board as #12"), "{said}");
    assert!(said.starts_with("Added: 1 added, 1 failed, 1 attached, 1 already there."), "{said}");
    assert!(said.contains("\"Launch\" (brd_1): 2/3 done"), "{said}");
    assert!(
        refused(&s, "board_write", json!({ "kind": "add", "board": "brd_1", "items": [] })).await.contains("1 to 50")
    );
    assert!(refused(&s, "board_write", json!({ "kind": "add_row", "board": "brd_1" })).await.contains("add_row"));

    let link = json!({ "kind": "link", "url": "https://ci.example.com/runs/43" });
    let attached = call(
        &s,
        "board_write",
        json!({ "kind": "attach", "board": "brd_1", "item": "#12", "to": ["https://ci.example.com/runs/43", "run_ab12"] }),
    )
    .await;
    assert!(attached["summary"].as_str().unwrap().contains("attached as proof to #12"), "{attached}");
    // Link as an agent sends it: no board, `kind` left out is before. One refused link doesn't stop the rest.
    let linked = call(
        &s,
        "link",
        json!({ "add": [{ "from": "#31", "to": "#12" }, { "from": "#12", "to": "#31" }],
                "remove": [{ "from": "#31", "to": "#12", "kind": "blocks" }] }),
    )
    .await;
    let text = linked["summary"].as_str().unwrap();
    assert!(
        text.contains("added: #31 before #12\nrefused: #12 before #31 (that would make a cycle)")
            && text.contains("not there: #31 blocks #12\n3 link(s): 1 added, 1 not there, 1 refused."),
        "{linked}"
    );
    let sent = fake.calls.lock().unwrap().iter().find(|(at, _)| at.ends_with("/relations/batch")).cloned().unwrap();
    assert_eq!(sent.1["add"][0], json!({ "from": "#31", "to": "#12", "kind": "before" }), "{sent:?}");
    call(&s, "board_write", json!({ "kind": "note", "board": "brd_1", "item": "#12", "text": "ok", "rev": 2 })).await;
    let stale = refused(
        &s,
        "board_write",
        json!({ "kind": "note", "board": "brd_1", "item": "#12", "text": "late", "rev": 1 }),
    )
    .await;
    assert!(
        stale.contains("at rev 2 now") && stale.contains("\"fix login\"") && stale.contains("Nothing was written"),
        "{stale}"
    );
    let asked = call(
        &s,
        "board_write",
        json!({ "kind": "ask", "board": "brd_1", "item": "#12", "who": "acc", "question": "Ship?", "options": ["Yes", "No"] }),
    )
    .await;
    assert!(
        asked["summary"].as_str().unwrap().contains("Asked on #12.")
            && asked["summary"].as_str().unwrap().contains("? \"Ship?\" (for Sam)"),
        "{asked}"
    );
    let none =
        refused(&s, "board_write", json!({ "kind": "note", "board": "brd_1", "item": "#77", "text": "x" })).await;
    assert!(none.contains("no row on this board has #77"), "{none}");

    // Groups are the plan: made, renamed, moved, deleted, and rows put in and out of them, by title.
    let made = call(&s, "board_write", json!({ "kind": "add_group", "board": "brd_1", "title": "Phase 3" })).await;
    assert!(made["summary"].as_str().unwrap().contains("Added a group"), "{made}");
    call(&s, "board_write", json!({ "kind": "rename_group", "board": "brd_1", "group": "phase 1", "title": "One" }))
        .await;
    call(&s, "board_write", json!({ "kind": "move_group", "board": "brd_1", "group": "Phase 2", "before": "Phase 1" }))
        .await;
    call(&s, "board_write", json!({ "kind": "group", "board": "brd_1", "item": "#12", "group": null })).await;
    call(&s, "board_write", json!({ "kind": "group", "board": "brd_1", "item": "#12", "group": "Phase 2" })).await;
    let ungrouped = refused(&s, "board_write", json!({ "kind": "group", "board": "brd_1", "item": "#12" })).await;
    assert!(ungrouped.contains("or null"), "{ungrouped}");
    let held =
        refused(&s, "board_write", json!({ "kind": "delete_group", "board": "brd_1", "group": "Phase 1" })).await;
    assert!(held.contains("every row in it was added by its own machine"), "the platform's refusal: {held}");
    let taken = refused(
        &s,
        "board_write",
        json!({ "kind": "detach", "board": "brd_1", "item": "#3", "what": "https://ci.example.com/runs/42" }),
    )
    .await;
    assert!(taken.contains("only the attachments its own machine made"), "the platform's refusal: {taken}");
    let no = refused(&s, "board_write", json!({ "kind": "drop", "board": "brd_1", "item": "#12" })).await;
    assert!(no.contains("its own machine added"), "{no}");

    let made = call(
        &s,
        "board_write",
        json!({ "kind": "create_board", "project": "prj_1", "title": "Epic", "goal": "Ship it" }),
    )
    .await;
    assert!(made["summary"].as_str().unwrap().contains("Made a board"), "{made}");
    let close = json!({ "kind": "close_board", "board": "brd_1", "done_note": "Log in.", "picked": "Keep both" });
    let closed = call(&s, "board_write", close).await;
    assert!(closed["summary"].as_str().unwrap().contains("Closed a board"), "{closed}");
    let empty = refused(&s, "board_write", json!({ "kind": "edit_board", "board": "brd_1" })).await;
    assert!(empty.contains("title or a goal"), "{empty}");

    let calls = fake.calls.lock().unwrap().clone();
    let resolve = calls.iter().find(|(a, _)| a.ends_with("/resolve")).unwrap();
    assert_eq!(resolve.1, json!({ "items": ["#30", "#99", "#31", "#12"] }), "one call resolves the batch: {resolve:?}");
    let puts: Vec<_> = calls.iter().filter(|(a, b)| a.starts_with("PUT ") && b["entry"] == "row").collect();
    assert_eq!(puts.len(), 3, "#99 never goes out: {puts:?}");
    assert_eq!(
        puts[0].1,
        json!({ "entry": "row", "zone": "zon_2", "pointer": { "kind": "forge_item", "id": "fi_30" } }),
        "the group is found by its title: {:?}",
        puts[0]
    );
    let rev = calls.iter().find(|(a, b)| a.starts_with("PUT ") && b["note"] == "ok").unwrap();
    assert_eq!(rev.1, json!({ "id": "row_1", "rev": 2, "note": "ok" }), "{rev:?}");
    assert!(!calls.iter().any(|(_, b)| b["note"] == "late"), "a stale note never goes out");
    let rename = calls.iter().find(|(a, b)| a.starts_with("PUT ") && b["title"] == "One").unwrap();
    assert_eq!(rename.1, json!({ "id": "zon_1", "rev": 1, "title": "One" }), "{rename:?}");
    let moves: Vec<_> =
        calls.iter().filter(|(a, _)| a.contains("/move")).map(|(a, b)| (a.as_str(), b.clone())).collect();
    assert_eq!(
        moves,
        [
            ("POST /api/daemon/boards/brd_1/entries/zon_2/move", json!({ "before": "zon_1" })),
            ("POST /api/daemon/boards/brd_1/entries/row_1/move", json!({ "rev": null, "zone": null, "before": null })),
            (
                "POST /api/daemon/boards/brd_1/entries/row_1/move",
                json!({ "rev": null, "zone": "zon_2", "before": null })
            ),
        ],
        "a move out of a group keeps its null zone: {calls:?}"
    );
    let zone = calls.iter().find(|(a, b)| a.starts_with("PUT ") && b["entry"] == "zone").unwrap();
    assert_eq!(zone.1, json!({ "entry": "zone", "title": "Phase 3" }), "{zone:?}");
    let ask = calls.iter().find(|(a, _)| a.ends_with("/rows/row_1/ask")).unwrap();
    assert_eq!(ask.1, json!({ "who": "acc", "question": "Ship?", "options": ["Yes", "No"] }), "{ask:?}");
    let make = calls.iter().find(|(a, _)| a.starts_with("POST /api/daemon/projects/prj_1/boards")).unwrap();
    assert_eq!(make.1, json!({ "title": "Epic", "goal": "Ship it" }), "{make:?}");
    let close = calls.iter().find(|(a, _)| a.starts_with("POST /api/daemon/boards/brd_1/close")).unwrap();
    assert_eq!(close.1, json!({ "done_note": "Log in.", "picked": "Keep both" }), "{close:?}");
    let attaches: Vec<_> =
        calls.iter().filter(|(a, _)| a.starts_with("POST /api/daemon/boards/brd_1/attachments")).collect();
    assert_eq!(
        attaches[0].1,
        json!({ "row": "row_1", "pointer": link, "role": "proof" }),
        "a link goes to the platform as proof: {attaches:?}"
    );
    assert_eq!(attaches[1].1["role"], "work", "a run is work: {attaches:?}");
    s.cancel().await.unwrap();
}

/// `link_doc` links a project Doc (pdc_…) or a Doc kept on this machine to a
/// board: in the strip, or with `row` on a row. A machine's Doc
/// goes with this machine's id and the title it has here; an id nothing on
/// this machine has is refused before anything goes out. `unlink_doc` takes
/// a Doc (bdc_…) off, and nothing else.
#[cfg(feature = "labs")]
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_links_docs_to_a_board() {
    let d = Daemon::child_with(&[]);
    let keys = arugula_e2e::DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let fake = FakeBoards::default();
    let url = fake_boards(fake.clone()).await;
    let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
    let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();
    let s = bridge(&d, Client::named("claude-code")).await;
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while call_raw(&s, "board_read", json!({ "project": "prj_1" })).await.is_error == Some(true) {
        assert!(std::time::Instant::now() < deadline, "never joined");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let pdc = "pdc_0123456789abcdef0123456789abcdef";
    let local = "00112233445566ff";
    let dir = d.state.join("docs").join(local);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("meta.json"),
        json!({ "id": local, "title": "Perf notes", "made": 1, "updated": 1, "by": "mcp:test" }).to_string(),
    )
    .unwrap();
    // A path out of the library is no Doc id, even where something is there.
    std::fs::create_dir_all(d.state.join("0011223344556")).unwrap();
    std::fs::write(d.state.join("0011223344556").join("meta.json"), json!({ "title": "Not a Doc" }).to_string())
        .unwrap();
    let posts = || -> Vec<(String, Value)> {
        fake.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(a, _)| a.contains("/docs") || a.contains("/attachments"))
            .cloned()
            .collect()
    };

    // A project Doc, in the strip.
    let said = call(&s, "board_write", json!({ "kind": "link_doc", "board": "brd_1", "doc": pdc })).await;
    assert!(said["summary"].as_str().unwrap().contains("Linked a Doc"), "{said}");
    assert_eq!(
        posts()[0],
        ("POST /api/daemon/boards/brd_1/docs".to_owned(), json!({ "pointer": { "kind": "doc", "id": pdc } }))
    );

    // This machine's Doc: its id and the title it has here.
    call(&s, "board_write", json!({ "kind": "link_doc", "board": "brd_1", "doc": local })).await;
    assert_eq!(
        posts()[1].1,
        json!({ "pointer": { "kind": "machine_doc", "machine": keys.id(), "doc": local, "title": "Perf notes" } })
    );

    // On a row, by its item.
    let on_row =
        call(&s, "board_write", json!({ "kind": "link_doc", "board": "brd_1", "doc": pdc, "row": "#12" })).await;
    assert!(on_row["summary"].as_str().unwrap().contains("Linked the Doc to #12"), "{on_row}");
    assert_eq!(
        posts()[2],
        (
            "POST /api/daemon/boards/brd_1/docs".to_owned(),
            json!({ "pointer": { "kind": "doc", "id": pdc }, "row": "row_1" })
        )
    );

    // An id this machine doesn't have, and one that is no Doc id, never go out.
    let unknown =
        refused(&s, "board_write", json!({ "kind": "link_doc", "board": "brd_1", "doc": "ffffffffffffffff" })).await;
    assert!(unknown.contains("neither a project Doc") && unknown.contains("doc list"), "{unknown}");
    assert!(
        refused(&s, "board_write", json!({ "kind": "link_doc", "board": "brd_1", "doc": "../0011223344556" }))
            .await
            .contains("neither")
    );
    assert_eq!(posts().len(), 3, "nothing went out for them");

    // Unlink: a Doc by its bdc_ id; nothing else.
    call(&s, "board_write", json!({ "kind": "unlink_doc", "board": "brd_1", "id": "bdc_1" })).await;
    assert!(posts().iter().any(|(a, _)| a == "DELETE /api/daemon/boards/brd_1/docs/bdc_1"), "{:?}", posts());
    let n = posts().len();
    assert!(
        refused(&s, "board_write", json!({ "kind": "unlink_doc", "board": "brd_1", "id": "att_1" }))
            .await
            .contains("bdc_")
    );
    assert_eq!(posts().len(), n, "an attachment is not a Doc: nothing went out");
    assert!(
        refused(&s, "board_write", json!({ "kind": "unlink_doc", "board": "brd_1", "id": "row_1" }))
            .await
            .contains("bdc_")
    );
    s.cancel().await.unwrap();
}

/// A fake control's platform for work that knows its issue (#372): the
/// project `prj_1` that the machine may write boards of while `granted`, the
/// rows of `#12` (one board, `brd_1` "Launch", row `row_1`) and of nothing
/// else, and the block states it is told. Every attach as it came: the body,
/// and the signing machine's id the test expects in it.
#[cfg(feature = "labs")]
#[derive(Clone, Default)]
struct FakeWork {
    granted: Arc<std::sync::atomic::AtomicBool>,
    machine: Arc<std::sync::Mutex<String>>,
    attached: Arc<std::sync::Mutex<Vec<Value>>>,
    told: Arc<std::sync::Mutex<Vec<Value>>>,
    /// The sentence control says of another machine's block that holds the
    /// row of #12 (Arugula #404): set, the claim check says it and an attach
    /// without `take` is refused 409; an attach with `take` clears it.
    holder: Arc<std::sync::Mutex<Option<String>>>,
    /// The claim checks asked, and the attaches that took the row.
    checked: Arc<std::sync::Mutex<Vec<Value>>>,
    /// The check sees no claim (a race: it was taken after the check).
    blind: Arc<std::sync::atomic::AtomicBool>,
    taken: Arc<std::sync::Mutex<Vec<Value>>>,
}

#[cfg(feature = "labs")]
async fn fake_work(f: FakeWork) -> String {
    use axum::{
        Json, Router,
        extract::State,
        http::StatusCode,
        response::IntoResponse,
        routing::{get, post, put},
    };
    use std::sync::atomic::Ordering::Relaxed;
    async fn reach(State(f): State<FakeWork>) -> Json<Value> {
        let powers = if f.granted.load(Relaxed) { json!(["boards.write"]) } else { json!(["boards.read"]) };
        Json(json!({ "projects": [{ "id": "prj_1", "name": "Launch crew", "powers": powers, "boards": 1 }] }))
    }
    async fn attach(State(f): State<FakeWork>, Json(b): Json<Value>) -> axum::response::Response {
        if !f.granted.load(Relaxed) {
            let said = json!({ "error": "no boards.write grant over this project", "reason": "agent_ungranted" });
            return (StatusCode::FORBIDDEN, Json(said)).into_response();
        }
        assert_eq!(b["machine"], f.machine.lock().unwrap().as_str(), "the block is the signer's: {b}");
        if b["issue"] == "#12" {
            let held = f.holder.lock().unwrap().clone();
            match (held, b["take"] == true) {
                (Some(said), false) => {
                    let said = json!({ "error": said, "reason": arugula_control_wire::boards::CLAIMED });
                    return (StatusCode::CONFLICT, Json(said)).into_response();
                }
                (Some(_), true) => {
                    f.holder.lock().unwrap().take();
                    f.taken.lock().unwrap().push(b.clone());
                }
                (None, _) => {}
            }
        }
        f.attached.lock().unwrap().push(b.clone());
        let on = if b["issue"] == "#12" {
            json!([{ "board": "brd_1", "title": "Launch", "row": "row_1" }])
        } else {
            json!([])
        };
        Json(json!({ "on": on })).into_response()
    }
    async fn check(State(f): State<FakeWork>, Json(b): Json<Value>) -> Json<Value> {
        assert_eq!(b["machine"], f.machine.lock().unwrap().as_str(), "the check is the signer's: {b}");
        f.checked.lock().unwrap().push(b.clone());
        let seen = b["issue"] == "#12" && !f.blind.load(std::sync::atomic::Ordering::Relaxed);
        let held = if seen { f.holder.lock().unwrap().clone() } else { None };
        Json(json!({ "held": held }))
    }
    async fn told(State(f): State<FakeWork>, Json(b): Json<Value>) -> Json<Value> {
        f.told.lock().unwrap().push(b);
        Json(json!({}))
    }
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .route("/api/daemon/issue-home", get(|| async { Json(json!({ "project": "prj_1", "home": "native" })) }))
        .route(arugula_control_wire::boards::AGENT_BOARD_REACH, get(reach))
        .route(arugula_control_wire::boards::AGENT_PROJECT_ATTACH_BLOCK, post(attach))
        .route(arugula_control_wire::boards::AGENT_PROJECT_CLAIM_CHECK, post(check))
        .route(arugula_control_wire::boards::AGENT_BLOCK_STATE, put(told))
        .with_state(f);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// A row another machine's agent holds refuses a start on its issue (Arugula
/// #404) before a pane opens, naming the holder, through `start_agent` and
/// through the API (`arugula agent --issue`); `take: true` starts it, and
/// control is told to take the row. A race that gets past the check is
/// refused at attach, and that agent's pane is closed.
#[cfg(all(unix, feature = "labs"))]
#[tokio::test(flavor = "multi_thread")]
async fn a_start_on_an_issue_another_agent_holds_is_refused_without_a_pane() {
    use std::sync::atomic::Ordering::Relaxed;
    let control = FakeWork::default();
    control.granted.store(true, Relaxed);
    let url = fake_work(control.clone()).await;
    let machine = control.machine.clone();
    let d = Daemon::child_in(&[], &[], |state| {
        let keys = arugula_e2e::DeviceKeys::load_or_create(&state.join("daemon.key")).unwrap();
        *machine.lock().unwrap() = keys.id();
        let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
        let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
        std::fs::write(state.join("control.json"), saved.to_string()).unwrap();
    });
    let s = bridge(&d, Client::named("claude-code")).await;
    let agent = |extra: Value| {
        let mut a = json!({ "agent": "acp", "command": format!("python3 {}", agentd::fake()), "prompt": "hello" });
        a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        a
    };
    let panes = || d.get("/api/panes").as_array().unwrap().len();
    // The daemon takes a moment to join the fake control; a start on a free
    // row asks first, and is on it.
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while control.attached.lock().unwrap().is_empty() {
        let r = call_raw(&s, "start_agent", agent(json!({ "issue": "#12" }))).await;
        let r = r.structured_content.unwrap_or_default();
        if r["issue"]["boards"][0]["title"] == "Launch" {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "never joined: {r}");
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    assert!(!control.checked.lock().unwrap().is_empty(), "it asked before it opened a pane");
    // A caller with no session name says none, and is checked as before
    // (Arugula #765).
    assert!(control.checked.lock().unwrap().iter().all(|b| b.get("session").is_none()));

    // Another machine's block holds the row: refused, naming it, no pane.
    let said = "#12 is being worked by Parser lane on geek-box, since 14:02 UTC: pass take: true to take it over";
    *control.holder.lock().unwrap() = Some(said.to_owned());
    let (before, attached) = (panes(), control.attached.lock().unwrap().len());
    let why = refused(&s, "start_agent", agent(json!({ "issue": "#12" }))).await;
    assert!(why.contains("Parser lane") && why.contains("geek-box") && why.contains("no agent was started"), "{why}");
    assert_eq!((panes(), control.attached.lock().unwrap().len()), (before, attached), "no pane, no attach");
    // Through the API, as `arugula agent --issue` does: 409, and no pane.
    let api = d.raw(
        "POST",
        "/api/blocks",
        Some(json!({ "type": "agent", "config": agent(json!({ "work": { "issue": "#12" } })) })),
    );
    assert_eq!(api.0, 409, "{api:?}");
    assert!(api.1.contains("Parser lane"), "{api:?}");
    assert_eq!(panes(), before);
    // Another issue is no one's.
    let free = call(&s, "start_agent", agent(json!({ "issue": "#99" }))).await;
    assert_eq!(free["issue"]["boards"], json!([]), "{free}");

    // take: true starts it, and control is told to take the row.
    let r = call(&s, "start_agent", agent(json!({ "issue": "#12", "take": true }))).await;
    assert_eq!(r["issue"]["boards"][0]["title"], "Launch", "{r}");
    assert_eq!(control.taken.lock().unwrap().len(), 1, "{:?}", control.taken.lock().unwrap());
    // The API's `work.take` too.
    *control.holder.lock().unwrap() = Some(said.to_owned());
    let opened =
        d.open_with(json!({ "type": "agent", "config": agent(json!({ "work": { "issue": "#12", "take": true } })) }));
    d.wait_for("its take", || control.taken.lock().unwrap().len() == 2);
    assert!(d.state(opened)["work"]["issue"] == "#12");

    // A race past the check: the attach is refused, and that agent's pane
    // closes, so no pane is left.
    *control.holder.lock().unwrap() = Some(said.to_owned());
    control.blind.store(true, Relaxed);
    let before = panes();
    let why = refused(&s, "start_agent", agent(json!({ "issue": "#12" }))).await;
    assert!(why.contains("Parser lane") && why.contains("no agent was started"), "{why}");
    d.wait_for("the pane to close", || panes() == before);
    s.cancel().await.unwrap();
}

/// An agent started on an issue (#372) is on its row: the block keeps the
/// issue and the board's title (control's answer), reports its title, and a
/// restart keeps them. Without the grant the block keeps its issue and the
/// answer says which grant would attach it; with no issue nothing changes;
/// an agent opened through the API with `work` (`arugula agent --issue`) is
/// attached too; a worktree's branch starts with the issue's number.
#[cfg(all(unix, feature = "labs"))]
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_started_on_an_issue_is_on_its_row() {
    use std::sync::atomic::Ordering::Relaxed;
    let control = FakeWork::default();
    control.granted.store(true, Relaxed);
    let url = fake_work(control.clone()).await;
    let machine = control.machine.clone();
    let mut d = Daemon::child_in(&[], &[], |state| {
        let keys = arugula_e2e::DeviceKeys::load_or_create(&state.join("daemon.key")).unwrap();
        *machine.lock().unwrap() = keys.id();
        let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
        let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
        std::fs::write(state.join("control.json"), saved.to_string()).unwrap();
    });
    let s = bridge(&d, Client::named("claude-code")).await;
    let agent = |extra: Value| {
        let mut a = json!({ "agent": "acp", "command": format!("python3 {}", agentd::fake()), "prompt": "hello" });
        a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        a
    };
    // The daemon takes a moment to join the fake control.
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while control.attached.lock().unwrap().is_empty() {
        let r = call_raw(&s, "start_agent", agent(json!({ "issue": "#12", "title": "Lexer lane" }))).await;
        let r = r.structured_content.unwrap_or_default();
        if r["issue"]["boards"][0]["title"] == "Launch" {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "never joined: {r}");
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let first = control.attached.lock().unwrap()[0].clone();
    assert_eq!(first["issue"], "#12", "{first}");
    // The block it started leads the issue's thread, by its name (Arugula #1439).
    assert_eq!(first["lead"], "Lexer lane", "{first}");
    let block: u64 = first["pane"].as_str().unwrap().parse().unwrap();
    let work = json!({ "issue": "#12", "project": "prj_1", "boards": [{ "project": "prj_1", "board": "brd_1", "title": "Launch", "row": "row_1" }] });
    assert_eq!(d.state(block)["work"], work);

    // The answer says it, too; the report carries the block's title.
    let r = call(&s, "start_agent", agent(json!({ "issue": "#12", "title": "Lexer lane" }))).await;
    assert_eq!(r["issue"]["boards"][0], json!({ "board": "brd_1", "title": "Launch", "row": "row_1" }), "{r}");
    assert!(r["summary"].as_str().unwrap().contains("attached to its row on \"Launch\""), "{r}");
    let reported = |block: u64, title: &str| {
        control
            .told
            .lock()
            .unwrap()
            .iter()
            .any(|b| b["pane"].as_str().is_some_and(|p| p.parse() == Ok(block)) && b["block"]["title"] == title)
    };
    d.wait_for("the report with its title", || reported(block, "Lexer lane"));

    // Kept across a restart, in the block's config and in its state.
    d.stop();
    d.start();
    d.wait_for("the block", || d.raw("GET", &format!("/api/blocks/{block}"), None).0 == 200);
    assert_eq!(d.state(block)["work"], work, "after a restart");
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(d.state.join("layout.json")).unwrap()).unwrap();
    assert_eq!(saved["panes"][block.to_string()]["config"]["work"], work);

    // No issue: nothing changes, and control is not asked.
    let asked = control.attached.lock().unwrap().len();
    let plain = call(&s, "start_agent", agent(json!({ "title": "Not on an issue" }))).await;
    assert!(plain.get("issue").is_none(), "{plain}");
    let plain_block = plain["block"].as_u64().unwrap();
    d.wait(plain_block, "idle");
    d.wait_for("its report", || {
        control.told.lock().unwrap().iter().any(|b| b["pane"] == plain_block.to_string().as_str())
    });
    let titled = control
        .told
        .lock()
        .unwrap()
        .iter()
        .any(|b| b["pane"] == plain_block.to_string().as_str() && b["block"].get("title").is_some());
    assert!(!titled, "a block on no issue reports no title: {:?}", control.told.lock().unwrap());
    assert_eq!(d.state(plain["block"].as_u64().unwrap())["work"], Value::Null);
    assert_eq!(control.attached.lock().unwrap().len(), asked);
    // A chat is no agent's work.
    let chat = json!({ "chat": true, "prompt": "hello", "issue": "#12" });
    assert!(refused(&s, "start_agent", chat).await.contains("issue is an agent's"));
    // An issue that isn't one is refused, an issue with no row is on none.
    assert!(refused(&s, "start_agent", agent(json!({ "issue": "twelve" }))).await.contains("#N"));
    let none = call(&s, "start_agent", agent(json!({ "issue": "#99" }))).await;
    assert_eq!(none["issue"]["boards"], json!([]), "{none}");
    assert!(none["issue"]["said"].as_str().unwrap().contains("no board"), "{none}");

    // Through the API, as `arugula agent --issue` does.
    let opened = d.open_with(json!({ "type": "agent", "config": agent(json!({ "work": { "issue": "#12" } })) }));
    d.wait_for("its row", || d.state(opened)["work"] == work);
    // One with no name yet leads the thread once its session names itself.
    // It names itself only after its nameless attach: a first turn that
    // retitles races that attach, which then carries the name, rightly.
    let named = d.open_with(json!({ "type": "agent", "config": agent(json!({ "work": { "issue": "#12" } })) }));
    let lead_of = |pane: u64| {
        let attached = control.attached.lock().unwrap().clone();
        attached
            .iter()
            .filter(|b| b["pane"] == pane.to_string().as_str())
            .map(|b| b["lead"].clone())
            .collect::<Vec<_>>()
    };
    d.wait_for("its nameless attach", || !lead_of(named).is_empty());
    assert_eq!(lead_of(named), [Value::Null], "nameless at first");
    d.wait(named, "idle");
    call(&s, "prompt_agent", json!({ "pane": named, "text": "retitle Docs lane" })).await;
    d.wait_for("its lead, by its name", || lead_of(named).contains(&json!("Docs lane")));
    let bad = d.raw(
        "POST",
        "/api/blocks",
        Some(json!({ "type": "agent", "config": agent(json!({ "work": { "issue": "x" } })) })),
    );
    assert_eq!(bad.0, 400, "{bad:?}");

    // A worktree's branch starts with the issue's number.
    let tmp = std::env::temp_dir().join(format!("arugula-372-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let tmp = tmp.canonicalize().unwrap();
    git(&tmp, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
    git(&tmp, &["init", "-q", "-b", "main", "work"]);
    let repo = tmp.join("work");
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&repo, &["remote", "add", "origin", tmp.join("origin.git").to_str().unwrap()]);
    git(&repo, &["push", "-q", "origin", "main"]);
    let wt =
        call(&s, "start_agent", agent(json!({ "issue": "#12", "title": "Lexer lane", "cwd": repo, "worktree": {} })))
            .await;
    assert!(wt["summary"].as_str().unwrap().contains("branch feat/12-lexer-lane"), "{wt}");
    let none = refused(&s, "start_agent", agent(json!({ "cwd": repo, "worktree": {} }))).await;
    assert!(none.contains("branch name"), "{none}");

    // Without the grant: the block keeps its issue; the answer says what to grant.
    control.granted.store(false, Relaxed);
    let r = call(&s, "start_agent", agent(json!({ "issue": "#12" }))).await;
    assert_eq!(r["issue"]["boards"], json!([]), "{r}");
    assert!(r["issue"]["said"].as_str().unwrap().contains("boards.write"), "{r}");
    assert_eq!(d.state(r["block"].as_u64().unwrap())["work"], json!({ "issue": "#12" }));

    s.cancel().await.unwrap();
    let _ = Command::new("git").args(["worktree", "prune"]).current_dir(&repo).status();
    let _ = std::fs::remove_dir_all(&tmp);
}

/// What a fake control saw of the staff rooms (Arugula #1338, #1340): each
/// lead asked, as `(machine, session)`; who leads each room now; each post
/// in one, with who led it then; each hosted session stopped, with its
/// reason. It refuses a lead while `refuse` is set, and calls `prj_1`
/// "Renamed crew" once `renamed` is. With `rows` set, it answers each
/// character asked for (Arugula #1907) with `chr_<project>` and the session
/// name `rows` holds, and keeps each ask in `asked`; without, it's a control
/// from before rows.
#[derive(Clone, Default)]
struct FakeStaff {
    rows: Arc<std::sync::Mutex<Option<String>>>,
    asked: Arc<std::sync::Mutex<Vec<Value>>>,
    machine: Arc<std::sync::Mutex<String>>,
    leads: Arc<std::sync::Mutex<Vec<(String, String)>>>,
    lead: Arc<std::sync::Mutex<std::collections::HashMap<String, Value>>>,
    posts: Arc<std::sync::Mutex<Vec<(String, Value, Value)>>>,
    stops: Arc<std::sync::Mutex<Vec<(String, Value)>>>,
    refuse: Arc<std::sync::atomic::AtomicBool>,
    renamed: Arc<std::sync::atomic::AtomicBool>,
    /// Characters' credentials asked for, and revoked (Arugula #1910).
    minted: Arc<std::sync::Mutex<Vec<Value>>>,
    revoked: Arc<std::sync::Mutex<Vec<Value>>>,
    /// What the mint answers: 0 a credential, else this status.
    mint_status: Arc<std::sync::atomic::AtomicU16>,
    /// The character credential each post carried.
    carried: Arc<std::sync::Mutex<Vec<Option<String>>>>,
    /// The mint refuses until some room has a lead, as control's does for
    /// a session that doesn't lead yet (Arugula #2464).
    mint_needs_lead: Arc<std::sync::atomic::AtomicBool>,
}

impl FakeStaff {
    /// Who leads `room` now (null: nobody).
    fn lead_of(&self, room: &str) -> Value {
        self.lead.lock().unwrap().get(room).cloned().unwrap_or(Value::Null)
    }
}

/// The staff rooms of `prj_1` ("Launch crew"), `dm_staff`, of `prj_2`
/// ("Other crew"), `dm_staff2`, and of `prj_3abcdef9` (another "Launch
/// crew"), `dm_staff3`, with their leads.
async fn fake_staff(f: FakeStaff) -> String {
    use arugula_control_wire::chat::{agent_messages, agent_room_lead, agent_staff_room};
    use arugula_control_wire::sessions::{
        AGENT_CHARACTERS, CHARACTER_CREDENTIALS, CHARACTER_CREDENTIALS_REVOKE, CHARACTER_HEADER, agent_session_stop,
    };
    use axum::{
        Json, Router,
        extract::{Path, Query, State},
        http::StatusCode,
        response::IntoResponse,
        routing::{get, post},
    };
    use std::sync::atomic::Ordering::Relaxed;
    fn room(f: &FakeStaff, id: &str) -> Value {
        let (project, name) = match id {
            "dm_staff" => ("prj_1", "Launch crew"),
            "dm_staff3" => ("prj_3abcdef9", "Launch crew"),
            "dm_home" => ("personal", "Personal"),
            _ => ("prj_2", "Other crew"),
        };
        let mut r = json!({
            "id": id, "kind": "dm", "name": format!("Chief of staff · {name}"), "project": project, "staff": true,
            "last": 0, "powers": ["threads.read", "threads.post"], "writable": true,
        });
        let lead = f.lead_of(id);
        if !lead.is_null() {
            r["lead"] = lead;
        }
        r
    }
    async fn lead(f: FakeStaff, id: &str, b: Value) -> axum::response::Response {
        if f.refuse.load(Relaxed) {
            let said = json!({ "error": "no threads.read grant over this project" });
            return (StatusCode::FORBIDDEN, Json(said)).into_response();
        }
        let machine = f.machine.lock().unwrap().clone();
        let session = b["session"].as_str().unwrap_or_default().to_owned();
        f.leads.lock().unwrap().push((machine.clone(), session.clone()));
        let now = json!({ "machine": machine, "machine_name": "test", "session": session });
        f.lead.lock().unwrap().insert(id.to_owned(), now);
        Json(room(&f, id)).into_response()
    }
    let home = |State(f): State<FakeStaff>, Query(q): Query<std::collections::HashMap<String, String>>| async move {
        let first = if f.renamed.load(std::sync::atomic::Ordering::Relaxed) { "Renamed crew" } else { "Launch crew" };
        match q.get("project").map(String::as_str) {
            Some("prj_2") => Json(json!({ "project": "prj_2", "name": "Other crew", "home": "native" })),
            Some(p @ ("prj_me" | "prj_me2")) => Json(
                json!({ "project": p, "name": format!("Mine {p}"), "home": "native", "owner": { "kind": "personal", "account": "a1" } }),
            ),
            Some("prj_3abcdef9") => Json(json!({ "project": "prj_3abcdef9", "name": "Launch crew", "home": "native" })),
            _ => Json(json!({ "project": "prj_1", "name": first, "home": "native" })),
        }
    };
    let character = |State(f): State<FakeStaff>, Json(b): Json<Value>| async move {
        f.asked.lock().unwrap().push(b.clone());
        let Some(session) = f.rows.lock().unwrap().clone() else { return StatusCode::NOT_FOUND.into_response() };
        let project = b["project"].as_str().unwrap_or_default();
        // A person's personal projects are one zone, with one home and one
        // character (Arugula #1909).
        let (id, chr, zone) = match project {
            "prj_1" => ("dm_staff", format!("chr_{project}"), "team:t1"),
            "prj_3abcdef9" => ("dm_staff3", format!("chr_{project}"), "team:t1"),
            "prj_me" | "prj_me2" => ("dm_home", "chr_mine".to_owned(), "account:a1"),
            _ => ("dm_staff2", format!("chr_{project}"), "team:t1"),
        };
        let row = json!({
            "id": chr, "template": b["template"], "zone": zone, "project": project,
            "session": session, "room": room(&f, id),
        });
        Json(row).into_response()
    };
    let mint = |State(f): State<FakeStaff>, Json(b): Json<Value>| async move {
        let unled = f.mint_needs_lead.load(Relaxed) && f.lead.lock().unwrap().is_empty();
        let mut minted = f.minted.lock().unwrap();
        minted.push(b);
        match if unled { 403 } else { f.mint_status.load(Relaxed) } {
            0 => {
                let expires_at = arugula_e2e::now_ms() + 3_600_000;
                Json(json!({ "token": format!("chc_{}", minted.len()), "expires_at": expires_at })).into_response()
            }
            404 => StatusCode::NOT_FOUND.into_response(),
            n => {
                let said = json!({ "error": "this machine doesn't lead that character's room", "reason": "character_credential" });
                (StatusCode::from_u16(n).unwrap(), Json(said)).into_response()
            }
        }
    };
    let mut app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route(AGENT_CHARACTERS, post(character))
        .route(CHARACTER_CREDENTIALS, post(mint))
        .route(
            CHARACTER_CREDENTIALS_REVOKE,
            post(|State(f): State<FakeStaff>, Json(b): Json<Value>| async move {
                f.revoked.lock().unwrap().push(b);
                Json(json!({}))
            }),
        )
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .route(arugula_control_wire::issues::AGENT_ISSUE_HOME, get(home))
        .route(
            &agent_session_stop("{ses}"),
            post(|State(f): State<FakeStaff>, Path(ses): Path<String>, Json(b): Json<Value>| async move {
                f.stops.lock().unwrap().push((ses.clone(), b));
                Json(json!({ "id": ses, "card": { "state": "stopped" } }))
            }),
        );
    for (project, id) in [("prj_1", "dm_staff"), ("prj_2", "dm_staff2"), ("prj_3abcdef9", "dm_staff3")] {
        app = app.route(
            &agent_staff_room(project),
            post(move |State(f): State<FakeStaff>| async move { Json(room(&f, id)) }),
        );
    }
    for id in ["dm_staff", "dm_staff2", "dm_staff3", "dm_home"] {
        app = app
            .route(
                &agent_room_lead(id),
                post(move |State(f): State<FakeStaff>, Json(b): Json<Value>| async move { lead(f, id, b).await }),
            )
            .route(
                &agent_messages(id),
                post(move |State(f): State<FakeStaff>, h: axum::http::HeaderMap, Json(b): Json<Value>| async move {
                    let carried = h.get(CHARACTER_HEADER).and_then(|v| v.to_str().ok()).map(str::to_owned);
                    f.carried.lock().unwrap().push(carried);
                    let mut posts = f.posts.lock().unwrap();
                    posts.push((id.to_owned(), b, f.lead_of(id)));
                    Json(json!({ "seq": posts.len() }))
                }),
            );
    }
    let app = app.with_state(f);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// A daemon joined to the fake control `url`, whose machine id `control`
/// then knows.
fn staff_daemon(control: &FakeStaff, url: String) -> Daemon {
    let machine = control.machine.clone();
    Daemon::child_in(&[], &[], |state| {
        let keys = arugula_e2e::DeviceKeys::load_or_create(&state.join("daemon.key")).unwrap();
        *machine.lock().unwrap() = keys.id();
        let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
        let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
        std::fs::write(state.join("control.json"), saved.to_string()).unwrap();
    })
}

/// `start_agent`'s arguments for a chief of staff, with `extra`.
fn chief_args(extra: Value) -> Value {
    let mut a = json!({
        "agent": "claude", "command": format!("python3 {}", agentd::fake()),
        "recipe": "chief-of-staff", "prompt": "brief me",
    });
    a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    a
}

/// [`chief_args`] started, once the daemon has joined the fake control:
/// until then the project can't be chosen, and nothing starts.
async fn start_chief(s: &Session, extra: Value) -> Value {
    start_chief_with(s, chief_args(extra)).await
}

/// `start_agent` with `args`, once the daemon has joined the fake control.
async fn start_chief_with(s: &Session, args: Value) -> Value {
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        let r = call_raw(s, "start_agent", args.clone()).await;
        if r.is_error != Some(true) {
            return r.structured_content.unwrap();
        }
        assert!(std::time::Instant::now() < deadline, "never joined: {:?}", r.content);
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// The first prompt agent block `block` was sent.
fn first_prompt(d: &Daemon, block: u64) -> String {
    d.wait(block, "idle");
    let sid = d.state(block)["session_id"].as_str().unwrap().to_owned();
    let sent = std::fs::read_to_string(d.sessions.join(format!("prompt-{sid}.json"))).unwrap();
    let sent: Value = serde_json::from_str(&sent).unwrap();
    sent[0]["text"].as_str().unwrap_or_default().to_owned()
}

/// `start_agent` `recipe` chief-of-staff (Arugula #1338) starts an agent
/// block titled "Chief of staff · <project>" in the project, its standing
/// instructions as its first prompt, and makes it the lead of the person's
/// staff room there, by its session's name: by the project's id, apart from
/// the title (Arugula #1457). No Labs flag is
/// needed. A refused lead still starts it and says why; one on an issue,
/// a worktree or a VM is refused, and any other recipe needs Labs.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn start_agent_starts_a_chief_of_staff_that_leads_the_staff_room() {
    use std::sync::atomic::Ordering::Relaxed;
    let control = FakeStaff::default();
    let url = fake_staff(control.clone()).await;
    let d = staff_daemon(&control, url);
    let s = bridge(&d, Client::named("claude-code")).await;
    let chief = chief_args;
    // Refused before a pane opens: it works the whole project, here.
    let panes = || d.get("/api/panes").as_array().unwrap().len();
    let before = panes();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    assert!(refused(&s, "start_agent", chief(json!({ "issue": "#12" }))).await.contains("whole project"));
    assert!(refused(&s, "start_agent", chief(json!({ "vm": true }))).await.contains("machine that starts it"));
    let other = json!({ "agent": "claude", "recipe": "fixer", "prompt": "hello" });
    assert!(refused(&s, "start_agent", other).await.contains("agent-delegation on"));
    assert_eq!(panes(), before, "no pane opened");

    // Arugula #1909: a personal project's home is its account zone's, which
    // only control's row names. A control with no rows has none, so
    // nothing starts there, saying why; a team's still does.
    let personal = json!({ "project": "prj_me" });
    let said = loop {
        let r = call_raw(&s, "start_agent", chief_args(personal.clone())).await;
        let said = format!("{:?}", r.content);
        if said.contains("personal projects") || std::time::Instant::now() > deadline {
            break said;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    };
    assert!(said.contains("no chief of staff for your personal projects: "), "{said}");
    assert_eq!(panes(), before, "no pane opened for a personal project");

    let r = start_chief(&s, json!({})).await;
    let block = r["block"].as_u64().unwrap();
    let me = control.machine.lock().unwrap().clone();
    let (name, session) = ("Chief of staff · Launch crew", "Chief of staff · prj_1");
    assert_eq!(*control.leads.lock().unwrap(), [(me.clone(), session.to_owned())], "{r}");
    let c = &r["chief_of_staff"];
    assert_eq!((&c["project"], &c["session"], &c["lead"]), (&json!("prj_1"), &json!(session), &json!(true)));
    assert!(c.get("moved_from").is_none(), "nobody led it: {r}");
    assert!(r["summary"].as_str().unwrap().contains("leads your person's staff room in Launch crew"), "{r}");

    // The lead names this block: its session is the block's, by its
    // config's `session`; its title is the project's name, for people.
    let pane = d.get("/api/panes").as_array().unwrap().iter().find(|p| p["id"] == block).cloned().unwrap();
    assert_eq!((&pane["kind"], &pane["title"]), (&json!("agent"), &json!(name)), "{pane}");
    // Its first prompt is the recipe, then what was asked; it works in the
    // project, whose staff room is the one it leads.
    let layout = || -> Value {
        serde_json::from_str(&std::fs::read_to_string(d.state.join("layout.json")).unwrap_or_default())
            .unwrap_or_default()
    };
    d.wait_for("its config saved", || !layout()["panes"][block.to_string()]["config"].is_null());
    let config = &layout()["panes"][block.to_string()]["config"];
    assert_eq!((&config["work"]["project"], &config["session"]), (&json!("prj_1"), &json!(session)), "{config}");
    let prompt = first_prompt(&d, block);
    assert!(
        prompt.starts_with("You are this project's chief of staff") && prompt.ends_with("\n\nbrief me"),
        "{prompt}"
    );
    assert!(config.get("recipe").is_none(), "no Claude Code subagent worn: {config}");
    // Arugula #1490: with no mode given, it starts as a board's lead does:
    // mode auto, the lead's tools and the person's own settings.
    let lead_allow: Vec<Value> = arugulad_base::approvals::LEAD_ALLOW.iter().map(|t| json!({ "tool": t })).collect();
    assert_eq!(
        (&config["permission_mode"], &config["allow"], &config["user_settings"]),
        (&json!("auto"), &json!(lead_allow), &json!(true)),
        "{config}"
    );

    // Control refuses the lead: it starts all the same, and says why.
    control.refuse.store(true, Relaxed);
    // A title of its own is only its title: its session is the project's.
    // A mode the caller names wins; tools it names are allowed beside the lead's.
    let mine = json!({ "prompt": "", "title": "My staff", "permission_mode": "acceptEdits", "allow": ["WebSearch"] });
    let r = call(&s, "start_agent", chief(mine)).await;
    let c = &r["chief_of_staff"];
    assert_eq!((&c["session"], &c["lead"]), (&json!(session), &json!(false)), "{r}");
    assert_eq!(c["closed"], json!([block]), "one session per project: {r}");
    assert!(c["said"].as_str().unwrap().contains("threads.read"), "{r}");
    assert_eq!(control.leads.lock().unwrap().len(), 1);
    let again = r["block"].as_u64().unwrap().to_string();
    d.wait_for("its config saved", || !layout()["panes"][&again]["config"].is_null());
    let config = &layout()["panes"][&again]["config"];
    let allow = config["allow"].as_array().unwrap();
    assert_eq!(
        (&config["permission_mode"], &config["user_settings"]),
        (&json!("acceptEdits"), &json!(true)),
        "{config}"
    );
    assert_eq!(allow[0], json!({ "tool": "WebSearch" }), "{config}");
    assert!(lead_allow.iter().all(|t| allow.contains(t)), "{config}");
    s.cancel().await.unwrap();
}

/// One chief of staff per person per project (Arugula #1340): starting one
/// where another leads the staff room moves it, leaving one lead. One on
/// another machine is told in staff while it still leads (so control tells
/// it) to stand down and hand over its place in the log; a hosted one is
/// stopped; one on this machine is closed once the new one has started,
/// its notes Doc carrying on, and one that can't start here closes nothing
/// (Arugula #1501). The new one's first prompt says which, and so where its
/// cursor comes from. Two projects' chiefs of staff on one machine go by
/// two names.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn starting_a_chief_of_staff_where_one_leads_moves_it() {
    let control = FakeStaff::default();
    let (title, name) = ("Chief of staff · Launch crew", "Chief of staff · prj_1");
    let elsewhere = json!({ "machine": "m_other", "machine_name": "mini", "session": name });
    control.lead.lock().unwrap().insert("dm_staff".into(), elsewhere.clone());
    let url = fake_staff(control.clone()).await;
    let d = staff_daemon(&control, url);
    let s = bridge(&d, Client::named("claude-code")).await;
    let me = control.machine.lock().unwrap().clone();
    let mine = json!({ "machine": me, "machine_name": "test", "session": name });
    let blocks = |title: &str| -> Vec<u64> {
        let panes = d.get("/api/panes");
        panes.as_array().unwrap().iter().filter(|p| p["title"] == title).filter_map(|p| p["id"].as_u64()).collect()
    };

    // Machine to machine: told in staff while it still leads, then the
    // lead is this block's.
    let r = start_chief(&s, json!({})).await;
    let first = r["block"].as_u64().unwrap();
    let c = &r["chief_of_staff"];
    assert_eq!(control.lead_of("dm_staff"), mine, "one lead, this machine's: {r}");
    let posts = control.posts.lock().unwrap().clone();
    assert_eq!(posts.len(), 1, "{posts:?}");
    let (room, post, led) = &posts[0];
    assert_eq!((room.as_str(), led), ("dm_staff", &elsewhere), "posted while the old one led");
    assert_eq!(post["session"], name, "{post}");
    let text = post["text"].as_str().unwrap();
    assert!(text.contains(&format!("{name} on mini: you no longer lead this room")), "{text}");
    assert!(text.contains("post your place in the log here"), "{text}");
    // An older recipe keeps its notes in a file on its machine: it hands
    // that over too (Arugula #1927).
    assert!(text.contains("If your notes are a file, post its JSON here too"), "{text}");
    let m = &c["moved_from"];
    assert_eq!((&m["machine_name"], &m["session"], &m["how"]), (&json!("mini"), &json!(name), &json!("told")), "{r}");
    let prompt = first_prompt(&d, first);
    assert!(prompt.contains(&format!("You take over from {name} on mini")), "{prompt}");
    assert!(prompt.contains("with none, its stand-down post gives you its notes"), "{prompt}");
    assert!(prompt.contains("## Taking over") && prompt.contains("## When you're moved"), "{prompt}");
    assert!(prompt.ends_with("\n\nbrief me"), "{prompt}");
    assert!(control.stops.lock().unwrap().is_empty());

    // Another project's chief of staff here goes by another name: the
    // first stays, and each room has its own lead.
    let r = start_chief(&s, json!({ "project": "prj_2" })).await;
    let other = r["block"].as_u64().unwrap();
    assert_eq!(r["chief_of_staff"]["session"], "Chief of staff · prj_2", "{r}");
    assert!(r["chief_of_staff"].get("moved_from").is_none(), "{r}");
    assert_eq!(blocks(title), [first]);
    assert_eq!(blocks("Chief of staff · Other crew"), [other]);
    assert_eq!(control.lead_of("dm_staff"), mine);
    assert_eq!(control.lead_of("dm_staff2")["session"], "Chief of staff · prj_2");

    // Arugula #1501: one that can't start here closes nothing. The block
    // that leads still runs and still leads, and the failed one is gone.
    let leads = control.leads.lock().unwrap().len();
    let r = call_raw(&s, "start_agent", chief_args(json!({ "command": "/nonexistent/arugula-agent" }))).await;
    assert_eq!(r.is_error, Some(true), "{:?}", r.content);
    let said = format!("{:?}", r.content);
    assert!(said.contains("couldn't start") && said.contains(&format!("%{first} still runs and leads")), "{said}");
    assert_eq!(blocks(title), [first], "the old one runs, the failed one is closed");
    assert_ne!(d.state(first)["status"], "exited");
    assert_eq!(control.lead_of("dm_staff"), mine, "still this machine's");
    assert_eq!(control.leads.lock().unwrap().len(), leads, "nobody else took the lead");
    assert_eq!(control.posts.lock().unwrap().len(), 1, "nobody told to stand down");

    // Started again here: the old block closes once the new one has
    // started, and its notes Doc is the new one's. Nobody else is told.
    let r = start_chief(&s, json!({})).await;
    let again = r["block"].as_u64().unwrap();
    let c = &r["chief_of_staff"];
    assert_eq!((&c["moved_from"]["how"], &c["closed"]), (&json!("here"), &json!([first])), "{r}");
    assert_eq!(blocks(title), [again], "one block for the project");
    assert_eq!(control.lead_of("dm_staff"), mine);
    assert_eq!(control.posts.lock().unwrap().len(), 1, "no post for a move on one machine");
    assert!(first_prompt(&d, again).contains("its notes Doc, pinned in staff, is yours: carry on from its cursor"));

    // Hosted to machine: the session is stopped, saying why; this block
    // leads, and starts from the log's head, saying so. The block here by
    // its name closes too.
    let hosted = json!({ "machine": "wsp_1", "machine_name": "", "session": "ses_1" });
    control.lead.lock().unwrap().insert("dm_staff".into(), hosted);
    let r = start_chief(&s, json!({ "prompt": "" })).await;
    let last = r["block"].as_u64().unwrap();
    let c = &r["chief_of_staff"];
    assert_eq!((&c["moved_from"]["how"], &c["closed"]), (&json!("stopped"), &json!([again])), "{r}");
    let stops = control.stops.lock().unwrap().clone();
    assert_eq!(stops.len(), 1, "{stops:?}");
    assert_eq!(stops[0].0, "ses_1");
    assert!(stops[0].1["reason"].as_str().unwrap().contains(&format!("moved to {name}")), "{stops:?}");
    assert_eq!(control.lead_of("dm_staff"), mine, "one lead, this machine's");
    assert_eq!(blocks(title), [last]);
    assert_eq!(control.posts.lock().unwrap().len(), 1, "a hosted one is stopped, not told in staff");
    let prompt = first_prompt(&d, last);
    assert!(prompt.contains("You take over from hosted session ses_1") && prompt.contains("start from the log's head"));
    s.cancel().await.unwrap();
}

/// A chief of staff started by an agent's token (Arugula #1856) closes the
/// old one here all the same: another agent's, which didn't start it and
/// couldn't close it itself, and the old chief of staff's own, starting its
/// replacement, once the answer has reached it. Two blocks never go on
/// under one session's name.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_chief_of_staff_an_agent_starts_closes_the_old_one() {
    let control = FakeStaff::default();
    let url = fake_staff(control.clone()).await;
    let d = staff_daemon(&control, url);
    let s = bridge(&d, Client::named("claude-code")).await;
    let title = "Chief of staff · Launch crew";
    let blocks = || -> Vec<u64> {
        let panes = d.get("/api/panes");
        panes.as_array().unwrap().iter().filter(|p| p["title"] == title).filter_map(|p| p["id"].as_u64()).collect()
    };
    let first = start_chief(&s, json!({})).await["block"].as_u64().unwrap();
    let fake = format!("python3 {}", agentd::fake());
    let worker = json!({ "agent": "claude", "command": fake, "title": "worker", "prompt": "hi" });
    let worker = call(&s, "start_agent", worker).await["block"].as_u64().unwrap();

    // Another agent starts it: the old block isn't its own, and closes.
    let r = tokio::task::block_in_place(|| agent_mcp(&d, worker, "start_agent", chief_args(json!({})))).unwrap();
    let second = r["block"].as_u64().unwrap();
    assert_eq!(r["chief_of_staff"]["closed"], json!([first]), "{r}");
    assert_eq!(blocks(), [second], "one block by its name");

    // The chief of staff starts its own replacement: its block closes too,
    // once it has the answer.
    let r = tokio::task::block_in_place(|| agent_mcp(&d, second, "start_agent", chief_args(json!({})))).unwrap();
    let third = r["block"].as_u64().unwrap();
    assert_eq!(r["chief_of_staff"]["closed"], json!([second]), "{r}");
    assert!(r["chief_of_staff"]["said"].as_str().unwrap().contains(&format!("%{second}, yours, in a moment")), "{r}");
    d.wait_for("the old one closed", || blocks() == [third]);
    assert_eq!(control.lead_of("dm_staff")["session"], "Chief of staff · prj_1");
    s.cancel().await.unwrap();
}

/// `start_agent` `character` cos (Arugula #1907) asks control for the
/// person's chief of staff's row in the project, found or made, and goes by
/// it: its session is the row's, it leads the row's room, and the answer
/// names its `chr_…`. `recipe` chief-of-staff beside it is the same start;
/// another recipe, another character or a board with it is refused. A
/// block here the daemon knows as the same character is the one it
/// replaces, whatever its session was called.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn start_agent_character_goes_by_its_row() {
    use std::sync::atomic::Ordering::Relaxed;
    let control = FakeStaff::default();
    *control.rows.lock().unwrap() = Some("Chief of staff · chr_a".into());
    let url = fake_staff(control.clone()).await;
    let d = staff_daemon(&control, url);
    let s = bridge(&d, Client::named("claude-code")).await;
    let fake = format!("python3 {}", agentd::fake());
    let cos = |extra: Value| {
        let mut a = json!({ "agent": "claude", "command": fake, "character": "cos", "prompt": "", "project": "prj_2" });
        a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        a
    };
    let panes = || d.get("/api/panes").as_array().unwrap().len();
    let before = panes();
    let said = refused(&s, "start_agent", cos(json!({ "character": "scribe" }))).await;
    assert!(said.contains("character scribe: no such character here (there's cos)"), "{said}");
    // A board's lead isn't started as a chief of staff (Arugula #2140).
    let said = refused(&s, "start_agent", cos(json!({ "character": "lead" }))).await;
    assert!(said.contains("character lead isn't started"), "{said}");
    let said = refused(&s, "start_agent", cos(json!({ "recipe": "board-lead" }))).await;
    assert!(said.contains("character cos and recipe board-lead are two agents"), "{said}");
    let said = refused(&s, "start_agent", cos(json!({ "board": "brd_1" }))).await;
    assert!(said.contains("not command, character, project"), "{said}");
    assert_eq!(panes(), before, "no pane opened");

    // Its row's session, and its room's lead. Control refuses the lead
    // here, so the second start finds this block by its row alone.
    control.refuse.store(true, Relaxed);
    let r = start_chief_with(&s, cos(json!({ "title": "Mine" }))).await;
    let first = r["block"].as_u64().unwrap();
    let c = &r["chief_of_staff"];
    assert_eq!(
        (&c["character"], &c["session"], &c["lead"]),
        (&json!("chr_prj_2"), &json!("Chief of staff · chr_a"), &json!(false)),
        "{r}"
    );
    assert_eq!(*control.asked.lock().unwrap().last().unwrap(), json!({ "template": "cos", "project": "prj_2" }));
    let config = &d.get("/api/panes").as_array().unwrap().iter().find(|p| p["id"] == first).cloned().unwrap();
    assert_eq!(config["title"], "Mine", "{config}");
    assert!(first_prompt(&d, first).starts_with("You are this project's chief of staff"));

    // The same character, under another name now: the block it replaces is
    // the one this daemon knows by the row, and the lead is the row's room's.
    control.refuse.store(false, Relaxed);
    *control.rows.lock().unwrap() = Some("Chief of staff · chr_b".into());
    let r = start_chief_with(&s, cos(json!({ "recipe": "chief-of-staff" }))).await;
    let c = &r["chief_of_staff"];
    assert_eq!(
        (&c["session"], &c["lead"], &c["closed"]),
        (&json!("Chief of staff · chr_b"), &json!(true), &json!([first])),
        "{r}"
    );
    let me = control.machine.lock().unwrap().clone();
    assert_eq!(*control.leads.lock().unwrap(), [(me, "Chief of staff · chr_b".to_owned())]);
    assert_eq!(control.lead_of("dm_staff2")["session"], "Chief of staff · chr_b");
    s.cancel().await.unwrap();
}

/// A chief of staff that nothing places (Arugula #1945: Start on the
/// Overview names no session and no pane beside it) opens in a session of
/// its room's project, never the machine's first one, whose project its
/// pane would show: a personal one never in a team's session. One there
/// already is reused, the one named after it first; with none, a new one by
/// its title is put in the project by hand.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_chief_of_staff_nothing_places_opens_in_its_own_projects_session() {
    use futures_util::SinkExt;
    let control = FakeStaff::default();
    *control.rows.lock().unwrap() = Some("Chief of staff · chr_a".into());
    let url = fake_staff(control.clone()).await;
    let d = staff_daemon(&control, url);
    let s = bridge(&d, Client::named("claude-code")).await;
    let pane = |id: &Value| d.get("/api/panes").as_array().unwrap().iter().find(|p| &p["id"] == id).cloned().unwrap();
    let wait_until = |what: &str, ok: &dyn Fn() -> bool| {
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while !ok() {
            assert!(std::time::Instant::now() < deadline, "never: {what}");
            std::thread::sleep(Duration::from_millis(100));
        }
    };

    // The machine's first session, put in the team's project by hand.
    let shell = call(&s, "run", json!({ "session": "arugula" })).await["pane"].clone();
    let team = pane(&shell)["session"].clone();
    let (mut ws, _) = tokio_tungstenite::connect_async(d.ws("/ws")).await.unwrap();
    let set = json!({ "op": "set_session_project", "session": team, "project": { "id": "prj_1", "name": "Launch crew", "team": "t1" } });
    let msg = json!({ "type": "intent", "id": 1, "intent": set });
    ws.send(tokio_tungstenite::tungstenite::Message::Text(msg.to_string().into())).await.unwrap();
    tokio::task::block_in_place(|| {
        wait_until("arugula in prj_1", &|| pane(&shell)["session_project"]["id"] == "prj_1")
    });
    let first = d.get("/api/panes").as_array().unwrap()[0]["session"].clone();

    // A personal one: a session of its own, in the personal project, not
    // the first session or the team's.
    let mine = start_chief(&s, json!({ "project": "prj_me" })).await["block"].clone();
    let p = pane(&mine);
    assert_eq!(p["session_name"], "Chief of staff · Personal", "{p}");
    assert!(p["session"] != team && p["session"] != first, "{p}");
    tokio::task::block_in_place(|| {
        wait_until("its session in prj_me", &|| pane(&mine)["session_project"]["id"] == "prj_me")
    });
    assert_eq!(pane(&mine)["session_project"]["team"], Value::Null, "no team sees it");
    assert_eq!(pane(&shell)["session_project"]["id"], "prj_1", "the team's session stays the team's");

    // The personal one again: its session, not another.
    let again = start_chief(&s, json!({ "project": "prj_me" })).await["block"].clone();
    assert_eq!(pane(&again)["session"], p["session"], "{}", pane(&again));
    let named = d
        .get("/api/panes")
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["session_name"] == "Chief of staff · Personal")
        .count();
    assert_eq!(named, 1, "one block, one session");

    // A team's: the session in its project already. (The fake's rows share
    // one session name, so this one replaces the personal block.)
    let theirs = start_chief(&s, json!({ "project": "prj_1" })).await["block"].clone();
    assert_eq!(pane(&theirs)["session"], team, "{}", pane(&theirs));

    // Control names no owner for prj_2, so it can't say whose it is (as
    // when it's away): a new session by the title all the same, in prj_2,
    // never the first one or a session in another project.
    let other = start_chief(&s, json!({ "project": "prj_2" })).await["block"].clone();
    let o = pane(&other);
    assert_eq!(o["session_name"], "Chief of staff · Other crew", "{o}");
    assert!(o["session"] != team && o["session"] != first, "{o}");
    tokio::task::block_in_place(|| {
        wait_until("its session in prj_2", &|| pane(&other)["session_project"]["id"] == "prj_2")
    });
    ws.close(None).await.ok();
    s.cancel().await.unwrap();
}

/// A person's personal projects are one zone (Arugula #1909, aru-145): a
/// chief of staff started in one of them goes by control's row for the
/// account's zone, leads its one home, and is titled for Personal; started
/// again from another personal project, it's the same one, moved, not a
/// second.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_chief_of_staff_in_a_personal_project_is_the_one_for_them_all() {
    let control = FakeStaff::default();
    *control.rows.lock().unwrap() = Some("Chief of staff · chr_mine".into());
    let url = fake_staff(control.clone()).await;
    let d = staff_daemon(&control, url);
    let s = bridge(&d, Client::named("claude-code")).await;
    let session = "Chief of staff · chr_mine";
    let r = start_chief(&s, json!({ "project": "prj_me" })).await;
    let first = r["block"].as_u64().unwrap();
    let c = &r["chief_of_staff"];
    assert_eq!(
        (&c["character"], &c["project"], &c["session"], &c["lead"]),
        (&json!("chr_mine"), &json!("prj_me"), &json!(session), &json!(true)),
        "{r}"
    );
    assert!(c["said"].as_str().unwrap().contains("leads your person's staff room in Personal"), "{r}");
    let pane = d.get("/api/panes").as_array().unwrap().iter().find(|p| p["id"] == first).cloned().unwrap();
    assert_eq!(pane["title"], "Chief of staff · Personal", "{pane}");
    assert_eq!(control.lead_of("dm_home")["session"], session);

    // From the other personal project: the same character, so the block it
    // replaces is the first, though its work is in prj_me.
    let r = start_chief(&s, json!({ "project": "prj_me2" })).await;
    let second = r["block"].as_u64().unwrap();
    let c = &r["chief_of_staff"];
    assert_eq!((&c["session"], &c["lead"], &c["closed"]), (&json!(session), &json!(true), &json!([first])), "{r}");
    let me = control.machine.lock().unwrap().clone();
    assert_eq!(*control.leads.lock().unwrap(), [(me.clone(), session.to_owned()), (me, session.to_owned())]);
    d.wait_for("the first one closed", || {
        let panes = d.get("/api/panes");
        panes
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["kind"] == "agent")
            .filter_map(|p| p["id"].as_u64())
            .collect::<Vec<_>>()
            == [second]
    });
    s.cancel().await.unwrap();
}

/// Agent block `id`'s own MCP session, with the token the daemon gives it
/// (`mcp::Tokens`: an HMAC of "arugula block {id}" under `mcp/key`).
async fn as_block(d: &Daemon, id: u64) -> Session {
    use hmac::{Hmac, KeyInit, Mac};
    let key = std::fs::read(d.state.join("mcp/key")).unwrap();
    let mut m = <Hmac<sha2::Sha256> as KeyInit>::new_from_slice(&key).unwrap();
    m.update(format!("arugula block {id}").as_bytes());
    let token = format!("ilb_{id}_{}", hex::encode(m.finalize().into_bytes()));
    let cfg =
        StreamableHttpClientTransportConfig::with_uri(format!("http://127.0.0.1:{}/mcp", d.port)).auth_header(token);
    Client::named("claude-code").serve(StreamableHttpClientTransport::from_config(cfg)).await.expect("as the block")
}

/// A character's calls carry its credential (Arugula #1910): the chief of
/// staff's own block's calls to control carry the one minted for its
/// (character, zone), asked for once and by its row's session; the
/// owner's, and another agent block's, carry none. A mint control refuses
/// refuses the call, never sends it as the machine; a control from before
/// credentials (404) takes it as the machine's. Closing the block revokes
/// it.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_characters_calls_carry_its_credential() {
    use std::sync::atomic::Ordering::Relaxed;
    let control = FakeStaff::default();
    *control.rows.lock().unwrap() = Some("Chief of staff · chr_a".into());
    let url = fake_staff(control.clone()).await;
    let d = staff_daemon(&control, url);
    let s = bridge(&d, Client::named("claude-code")).await;
    let fake = format!("python3 {}", agentd::fake());
    let cos = json!({ "agent": "claude", "command": fake, "character": "cos", "prompt": "", "project": "prj_2" });
    let block = start_chief_with(&s, cos).await["block"].as_u64().unwrap();
    let config = d.get("/api/panes").as_array().unwrap().iter().find(|p| p["id"] == block).cloned().unwrap();
    assert!(!config.to_string().contains("chc_"), "no credential in its config: {config}");
    let post = json!({ "room": "dm_staff2", "text": "hi" });

    // Its own block's calls carry its credential, minted once.
    let me = as_block(&d, block).await;
    for _ in 0..2 {
        let r = call(&me, "post_thread", post.clone()).await;
        assert!(!r.to_string().contains("chc_"), "never in an answer: {r}");
    }
    let minted = control.minted.lock().unwrap().clone();
    assert_eq!(minted, [json!({ "character": "chr_prj_2", "zone": "team:t1", "session": "Chief of staff · chr_a" })]);
    // The owner's own calls, and another agent block's, are the machine's.
    call(&s, "post_thread", post.clone()).await;
    let other = call(&s, "start_agent", json!({ "agent": "claude", "command": fake, "prompt": "hi" })).await;
    let other = as_block(&d, other["block"].as_u64().unwrap()).await;
    call(&other, "post_thread", post.clone()).await;
    let carried = std::mem::take(&mut *control.carried.lock().unwrap());
    assert_eq!(carried, [Some("chc_1".to_owned()), Some("chc_1".to_owned()), None, None]);

    // Closing its block revokes its credential.
    call(&s, "close", json!({ "pane": block })).await;
    let revoked = || control.revoked.lock().unwrap().clone();
    for _ in 0..100 {
        if !revoked().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let gone = json!({ "character": "chr_prj_2", "zone": "team:t1", "session": "Chief of staff · chr_a" });
    assert_eq!(revoked(), [gone], "its session's alone (Arugula #1914)");

    // Started again, a mint control refuses refuses the call: it isn't sent
    // as the machine.
    control.mint_status.store(403, Relaxed);
    let cos = json!({ "agent": "claude", "command": fake, "character": "cos", "prompt": "", "project": "prj_2" });
    let block = start_chief_with(&s, cos).await["block"].as_u64().unwrap();
    let me = as_block(&d, block).await;
    let why = refused(&me, "post_thread", post.clone()).await;
    assert!(why.contains("this character's session has no credential for its calls"), "{why}");
    assert!(control.carried.lock().unwrap().is_empty(), "nothing posted");
    // A control from before credentials takes it as the machine's.
    control.mint_status.store(404, Relaxed);
    call(&me, "post_thread", post.clone()).await;
    assert_eq!(*control.carried.lock().unwrap(), [None]);
    me.cancel().await.unwrap();
    other.cancel().await.unwrap();
    s.cancel().await.unwrap();
}

/// A new chief of staff's very first tool call is a character's call
/// (First run v2's hello, Arugula #2452): it's sent only once the block
/// leads its staff room, so control mints its credential and the post goes
/// (Arugula #2464). Control refuses the mint to a session that doesn't lead
/// yet.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_chief_of_staffs_first_call_comes_after_it_leads() {
    use std::sync::atomic::Ordering::Relaxed;
    let control = FakeStaff::default();
    *control.rows.lock().unwrap() = Some("Chief of staff · chr_a".into());
    control.mint_needs_lead.store(true, Relaxed);
    let url = fake_staff(control.clone()).await;
    let d = staff_daemon(&control, url);
    let s = bridge(&d, Client::named("claude-code")).await;
    // Its first turn is the hello, at once.
    let script = d.state.join("cos-script.json");
    let hello =
        json!({ "mcp": "post_thread", "args": { "room": "dm_staff2", "text": "Hi, I'm your chief of staff." } });
    std::fs::write(&script, json!({ "turns": [[hello]] }).to_string()).unwrap();
    let fake = format!("python3 {} --demo {}", agentd::fake(), script.display());
    let cos = json!({ "agent": "claude", "command": fake, "character": "cos", "prompt": "", "project": "prj_2" });
    let block = start_chief_with(&s, cos).await["block"].as_u64().unwrap();
    d.wait(block, "idle");
    let posted = || control.posts.lock().unwrap().clone();
    for _ in 0..100 {
        if !posted().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let posts = posted();
    assert_eq!(posts.len(), 1, "the hello, posted: {posts:?}; minted {:?}", control.minted.lock().unwrap());
    let (room, said, lead) = &posts[0];
    assert_eq!((room.as_str(), &said["text"]), ("dm_staff2", &json!("Hi, I'm your chief of staff.")));
    assert_eq!(lead["session"], "Chief of staff · chr_a", "it led the room when it posted");
    assert_eq!(*control.carried.lock().unwrap(), [Some("chc_1".to_owned())], "with its credential, minted once");
    // Its first prompt is still its recipe, sent once.
    assert!(first_prompt(&d, block).contains("chief of staff"));
    s.cancel().await.unwrap();
}

/// `start_agent` `keep` (Arugula #2450): asked again for a project whose
/// chief of staff already runs here, it answers with that block and starts
/// nothing, so a reload's or a second window's start is no second one. A
/// start without it replaces the running one, as Restart does.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_kept_start_finds_the_running_chief_of_staff() {
    let control = FakeStaff::default();
    let url = fake_staff(control.clone()).await;
    let d = staff_daemon(&control, url);
    let s = bridge(&d, Client::named("claude-code")).await;
    let agents = || {
        d.get("/api/panes")
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["title"].as_str().is_some_and(|t| t.starts_with("Chief of staff")))
            .count()
    };
    let first = start_chief(&s, json!({ "keep": true })).await;
    let block = first["block"].as_u64().unwrap();
    assert!(first["chief_of_staff"]["closed"].is_null(), "{first}");
    assert_eq!(agents(), 1);

    let again = start_chief(&s, json!({ "keep": true })).await;
    assert_eq!(again["block"].as_u64(), Some(block), "{again}");
    assert!(again["chief_of_staff"]["said"].as_str().unwrap().contains("already runs here"), "{again}");
    assert_eq!(agents(), 1, "nothing new started");

    let replaced = start_chief(&s, json!({})).await;
    assert_ne!(replaced["block"].as_u64(), Some(block), "{replaced}");
    assert_eq!(replaced["chief_of_staff"]["closed"], json!([block]), "{replaced}");
    s.cancel().await.unwrap();
}

/// Two of a person's projects with one name (Arugula #1457): their chiefs
/// of staff on one machine go by their projects' ids, so the second start
/// leaves the first, and each leads its own staff room; started again, each
/// closes only its own. A project renamed since keeps its session, and its
/// block takes the new name. One from before sessions went by the project's
/// id (its session its title) is closed for its project, never another's.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn chiefs_of_staff_of_two_projects_with_one_name_each_keep_their_room() {
    use std::sync::atomic::Ordering::Relaxed;
    let control = FakeStaff::default();
    let url = fake_staff(control.clone()).await;
    let d = staff_daemon(&control, url);
    let s = bridge(&d, Client::named("claude-code")).await;
    let me = control.machine.lock().unwrap().clone();
    let blocks = |title: &str| -> Vec<u64> {
        let panes = d.get("/api/panes");
        panes.as_array().unwrap().iter().filter(|p| p["title"] == title).filter_map(|p| p["id"].as_u64()).collect()
    };
    let title = "Chief of staff · Launch crew";
    let (one, three) = ("Chief of staff · prj_1", "Chief of staff · prj_3abcdef9");

    // From an older daemon: prj_1's chief of staff here goes by its title,
    // and leads; prj_3abcdef9 has one of that title too, leading nothing.
    let fake = format!("python3 {}", agentd::fake());
    let old = |project: &str| json!({ "agent": "claude", "command": fake, "project": project, "title": title, "prompt": "hi" });
    let old_one = call(&s, "start_agent", old("prj_1")).await["block"].as_u64().unwrap();
    let old_three = call(&s, "start_agent", old("prj_3abcdef9")).await["block"].as_u64().unwrap();
    let led = json!({ "machine": me, "machine_name": "test", "session": title });
    control.lead.lock().unwrap().insert("dm_staff".into(), led);

    // Upgraded: prj_1's is moved to one going by the project's id, and the
    // other project's stays.
    let r = start_chief(&s, json!({})).await;
    let first = r["block"].as_u64().unwrap();
    let c = &r["chief_of_staff"];
    assert_eq!((&c["session"], &c["closed"]), (&json!(one), &json!([old_one])), "{r}");
    assert_eq!(c["moved_from"]["how"], "here", "{r}");
    let r = start_chief(&s, json!({ "project": "prj_3abcdef9" })).await;
    let second = r["block"].as_u64().unwrap();
    let c = &r["chief_of_staff"];
    assert_eq!((&c["session"], &c["closed"]), (&json!(three), &json!([old_three])), "{r}");
    assert!(c.get("moved_from").is_none(), "{r}");
    let mut both = blocks(title);
    both.sort();
    assert_eq!(both, [first, second], "the first stays, by the same title");
    assert_eq!(control.lead_of("dm_staff")["session"], one);
    assert_eq!(control.lead_of("dm_staff3")["session"], three);

    // Started again, each closes its own block only.
    let r = start_chief(&s, json!({ "project": "prj_3abcdef9" })).await;
    let again = r["block"].as_u64().unwrap();
    let c = &r["chief_of_staff"];
    assert_eq!((&c["session"], &c["closed"]), (&json!(three), &json!([second])), "{r}");
    let r = start_chief(&s, json!({})).await;
    let first_again = r["block"].as_u64().unwrap();
    let c = &r["chief_of_staff"];
    assert_eq!((&c["session"], &c["closed"]), (&json!(one), &json!([first])), "{r}");
    assert_eq!(control.lead_of("dm_staff")["session"], one);
    assert_eq!(control.lead_of("dm_staff3")["session"], three);

    // prj_1 renamed: same session, so the same lead and the old block
    // closed; the new block reads the new name.
    control.renamed.store(true, Relaxed);
    let r = start_chief(&s, json!({})).await;
    let renamed = r["block"].as_u64().unwrap();
    let c = &r["chief_of_staff"];
    assert_eq!((&c["session"], &c["closed"]), (&json!(one), &json!([first_again])), "{r}");
    assert_eq!(blocks("Chief of staff · Renamed crew"), [renamed]);
    assert_eq!(blocks(title), [again], "the other project's stays");
    assert_eq!(control.lead_of("dm_staff")["session"], one);
    assert!(control.posts.lock().unwrap().is_empty(), "nobody told to stand down elsewhere");
    s.cancel().await.unwrap();
}

/// `start_agent` `recipe` board-lead (Arugula #1440) starts a board's lead
/// with no Labs flag: its standing instructions, then its prompt, as its
/// first prompt, and nothing worn. A Claude Code agent on an issue is told
/// first that it leads the issue's thread. A lead on an issue, or
/// issue-agent with no issue, is refused before a pane opens.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn start_agent_starts_a_board_lead_and_tells_an_issue_agent_its_thread() {
    let d = Daemon::child_env(&[], &[]);
    let s = bridge(&d, Client::named("claude-code")).await;
    let fake = format!("python3 {}", agentd::fake());
    let panes = || d.get("/api/panes").as_array().unwrap().len();
    let before = panes();
    let on_issue = json!({ "agent": "claude", "recipe": "board-lead", "issue": "#12", "prompt": "Run it" });
    assert!(refused(&s, "start_agent", on_issue).await.contains("whole board"));
    let no_issue = json!({ "agent": "claude", "recipe": "issue-agent", "prompt": "Fix it" });
    assert!(refused(&s, "start_agent", no_issue).await.contains("give issue"));
    assert_eq!(panes(), before, "no pane opened");

    let lead = json!({ "agent": "claude", "command": fake, "recipe": "board-lead", "prompt": "Run brd_1" });
    let block = call(&s, "start_agent", lead).await["block"].as_u64().unwrap();
    let prompt = first_prompt(&d, block);
    assert!(prompt.starts_with("You are the lead of one board") && prompt.ends_with("\n\nRun brd_1"), "{prompt}");
    assert!(d.state(block)["recipe"].is_null(), "no Claude Code subagent worn");

    let agent = json!({ "agent": "claude", "command": fake, "issue": "#12", "prompt": "Fix it" });
    let block = call(&s, "start_agent", agent).await["block"].as_u64().unwrap();
    let prompt = first_prompt(&d, block);
    assert!(prompt.starts_with("You are the agent on one issue"), "{prompt}");
    assert!(prompt.ends_with("\n\nYour issue is #12.\n\nFix it"), "{prompt}");
    s.cancel().await.unwrap();
}

/// A fake control's platform with two projects whose boards this machine
/// writes (#430): `prj_1` "Launch crew" holds #12 and #7 (and #5, which no board has a row for), `prj_2` "Other
/// crew" holds #7 and is the one `acme/linked` is linked to. A caller with no
/// linked repo is in the personal `prj_me` ("Personal"), which this machine
/// doesn't write; a named project is that one. #12 reads with its timeline.
/// Every attach as it came: the project, then the body.
#[cfg(feature = "labs")]
#[derive(Clone, Default)]
struct FakeHomes {
    machine: Arc<std::sync::Mutex<String>>,
    attached: Arc<std::sync::Mutex<Vec<(String, Value)>>>,
}

/// An `iss_` id of #12 in `prj_1`.
#[cfg(feature = "labs")]
const ISS_12: &str = "iss_0123456789abcdef0123456789abcdef";

#[cfg(feature = "labs")]
async fn fake_homes(f: FakeHomes) -> String {
    use axum::{
        Json, Router,
        extract::{Path, Query, State},
        http::StatusCode,
        response::IntoResponse,
        routing::{get, post, put},
    };
    async fn reach() -> Json<Value> {
        let p = |id: &str, name: &str| json!({ "id": id, "name": name, "powers": ["boards.write"], "boards": 1 });
        Json(json!({ "projects": [p("prj_1", "Launch crew"), p("prj_2", "Other crew")] }))
    }
    async fn home(Query(q): Query<std::collections::HashMap<String, String>>) -> Json<Value> {
        let project = match (q.get("project"), q.get("repo").map(String::as_str)) {
            (Some(p), _) => p.as_str(),
            (None, Some("acme/linked")) => "prj_2",
            _ => "prj_me",
        };
        let name = match project {
            "prj_1" => "Launch crew",
            "prj_2" => "Other crew",
            _ => "Personal",
        };
        Json(json!({ "project": project, "name": name, "home": "native" }))
    }
    async fn issue(Path((project, number)): Path<(String, u64)>) -> axum::response::Response {
        match (project.as_str(), number) {
            ("prj_1", 12) => Json(json!({ "id": ISS_12, "project": project, "number": 12, "title": "Lexer",
                                          "state": "open", "author": "a1" }))
            .into_response(),
            ("prj_1", 7 | 5) | ("prj_2", 7) => Json(json!({ "project": project, "number": number })).into_response(),
            _ => StatusCode::NOT_FOUND.into_response(),
        }
    }
    async fn by_id(Path(id): Path<String>) -> axum::response::Response {
        match id == ISS_12 {
            true => Json(json!({ "id": id, "project": "prj_1", "number": 12 })).into_response(),
            false => StatusCode::NOT_FOUND.into_response(),
        }
    }
    async fn attach(
        State(f): State<FakeHomes>,
        Path(project): Path<String>,
        Json(b): Json<Value>,
    ) -> axum::response::Response {
        assert_eq!(b["machine"], f.machine.lock().unwrap().as_str(), "the block is the signer's: {b}");
        f.attached.lock().unwrap().push((project.clone(), b.clone()));
        let on = match (project.as_str(), b["issue"].as_str().unwrap_or_default()) {
            ("prj_1", "#12" | "#7") => json!([{ "board": "brd_1", "title": "Launch", "row": "row_1" }]),
            ("prj_2", "#7") => json!([{ "board": "brd_2", "title": "Other", "row": "row_2" }]),
            _ => json!([]),
        };
        Json(json!({ "on": on })).into_response()
    }
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .route("/api/daemon/issue-home", get(home))
        .route(arugula_control_wire::issues::AGENT_PROJECT_ISSUE, get(issue))
        .route(arugula_control_wire::issues::AGENT_ISSUE, get(by_id))
        .route(arugula_control_wire::issues::AGENT_ISSUE_EVENTS, get(|| async { Json(json!({ "events": [] })) }))
        .route(arugula_control_wire::boards::AGENT_BOARD_REACH, get(reach))
        .route(arugula_control_wire::boards::AGENT_PROJECT_ATTACH_BLOCK, post(attach))
        .route(
            arugula_control_wire::boards::AGENT_PROJECT_CLAIM_CHECK,
            post(|| async { Json(json!({ "held": null })) }),
        )
        .route(arugula_control_wire::boards::AGENT_BLOCK_STATE, put(|| async { Json(json!({})) }))
        .with_state(f);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// #430: an agent started on an issue is attached in the project that holds
/// the issue, not the caller's: the caller here is in no linked repo, and
/// this machine writes the boards of two projects. `iss_…` names its
/// project; a `#N` two projects hold goes to the one linked to the agent's
/// repo, else is refused naming both; with no `issue`, a worktree's branch
/// `fix/12-…` is on #12 if a board has a row for it, and says so, and a
/// branch that names no row, or isn't one, is on nothing and no error.
#[cfg(all(unix, feature = "labs"))]
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_is_attached_in_the_project_of_its_issue() {
    let control = FakeHomes::default();
    let url = fake_homes(control.clone()).await;
    let machine = control.machine.clone();
    let d = Daemon::child_in(&[], &[], |state| {
        let keys = arugula_e2e::DeviceKeys::load_or_create(&state.join("daemon.key")).unwrap();
        *machine.lock().unwrap() = keys.id();
        let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
        let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
        std::fs::write(state.join("control.json"), saved.to_string()).unwrap();
    });
    let s = bridge(&d, Client::named("claude-code")).await;
    let agent = |extra: Value| {
        let mut a = json!({ "agent": "acp", "command": format!("python3 {}", agentd::fake()), "prompt": "hello" });
        a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        a
    };
    let last = || control.attached.lock().unwrap().last().cloned().unwrap();
    // A clone linked to `acme/linked` (prj_2) through a second remote; its
    // origin is a local one the worktrees branch from.
    let tmp = std::env::temp_dir().join(format!("arugula-430-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let tmp = tmp.canonicalize().unwrap();
    git(&tmp, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
    git(&tmp, &["init", "-q", "-b", "main", "work"]);
    let repo = tmp.join("work");
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&repo, &["remote", "add", "origin", tmp.join("origin.git").to_str().unwrap()]);
    git(&repo, &["remote", "add", "gh", "https://github.com/acme/linked.git"]);
    git(&repo, &["push", "-q", "origin", "main"]);

    // The lead is in no linked repo, the agent works in a linked one, and
    // #12 is an issue of the other project: it is attached there. (The
    // daemon takes a moment to join the fake control.)
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let r = loop {
        let r = call_raw(&s, "start_agent", agent(json!({ "issue": "#12", "cwd": repo }))).await;
        let r = r.structured_content.unwrap_or_default();
        if r["issue"]["boards"][0]["title"] == "Launch" {
            break r;
        }
        assert!(std::time::Instant::now() < deadline, "never attached: {r}");
        tokio::time::sleep(Duration::from_millis(300)).await;
    };
    assert_eq!(last().0, "prj_1", "{r}");

    // iss_…: its project and number, whatever the cwd.
    let r = call(&s, "start_agent", agent(json!({ "issue": ISS_12 }))).await;
    assert_eq!(r["issue"]["issue"], "#12", "{r}");
    assert_eq!(r["issue"]["boards"][0]["title"], "Launch", "{r}");
    assert_eq!((last().0, last().1["issue"].clone()), ("prj_1".to_owned(), json!("#12")));
    let gone = refused(&s, "start_agent", agent(json!({ "issue": "iss_ffffffffffffffffffffffffffffffff" }))).await;
    assert!(gone.contains("iss_ffff"), "{gone}");

    // #7 is in both projects: the agent's repo decides, else it is refused.
    let r = call(&s, "start_agent", agent(json!({ "issue": "#7", "cwd": repo }))).await;
    assert_eq!(r["issue"]["boards"][0]["title"], "Other", "{r}");
    assert_eq!(last().0, "prj_2");
    let both = refused(&s, "start_agent", agent(json!({ "issue": "#7" }))).await;
    assert!(both.contains("prj_1") && both.contains("prj_2"), "{both}");

    // A worktree's branch names #12, and a board has its row.
    let r = call(&s, "start_agent", agent(json!({ "cwd": repo, "worktree": { "branch": "fix/12-lexer" } }))).await;
    assert_eq!(r["issue"]["issue"], "#12", "{r}");
    assert_eq!(r["issue"]["boards"][0]["title"], "Launch", "{r}");
    assert!(r["issue"]["said"].as_str().unwrap().contains("from the branch fix/12-lexer"), "{r}");
    let block = r["block"].as_u64().unwrap();
    d.wait_for("its work", || d.state(block)["work"]["issue"] == "#12");
    assert_eq!(d.state(block)["work"]["boards"][0]["row"], "row_1");
    assert_eq!(last().0, "prj_1");

    // #5 has no row, #99 and #3 are no issue, and the rest aren't branches of one: nothing attached, no error.
    for branch in ["chore/5-x", "feat/99-x", "feat/3-x", "wip/12-x", "fix/12", "fix/x-12", "fix/+12-x"] {
        let r = call(&s, "start_agent", agent(json!({ "cwd": repo, "worktree": { "branch": branch } }))).await;
        assert!(r.get("issue").is_none(), "{branch}: {r}");
        assert_eq!(d.state(r["block"].as_u64().unwrap())["work"], Value::Null, "{branch}");
    }

    s.cancel().await.unwrap();
    let _ = Command::new("git").args(["worktree", "prune"]).current_dir(&repo).status();
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Arugula #771: an agent started on `#12` from a clone no project of
/// #12's links reads `#12` in #12's project, not the clone's or the
/// personal one: its block keeps the project, its MCP calls' current
/// project is that one, and its environment says it for `arugula issue`.
/// A `#N` that isn't there names the project it looked in and why.
#[cfg(all(unix, feature = "labs"))]
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_started_on_an_issue_reads_it_in_its_project() {
    let control = FakeHomes::default();
    let url = fake_homes(control.clone()).await;
    let machine = control.machine.clone();
    let d = Daemon::child_in(&[], &[], |state| {
        let keys = arugula_e2e::DeviceKeys::load_or_create(&state.join("daemon.key")).unwrap();
        *machine.lock().unwrap() = keys.id();
        let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
        let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
        std::fs::write(state.join("control.json"), saved.to_string()).unwrap();
    });
    let s = bridge(&d, Client::named("claude-code")).await;
    // A clone of a GitHub repo no project links: on its own, "#N" there is
    // the personal project's.
    let repo = d.sessions.join("unlinked");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["remote", "add", "origin", "https://github.com/acme/unlinked.git"]);
    let start = json!({ "agent": "acp", "command": format!("python3 {}", agentd::fake()), "prompt": "env ARUGULA_PROJECT",
                "issue": "#12", "cwd": repo });
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let r = loop {
        let r = call_raw(&s, "start_agent", start.clone()).await;
        let r = r.structured_content.unwrap_or_default();
        if r["issue"]["boards"][0]["title"] == "Launch" {
            break r;
        }
        assert!(std::time::Instant::now() < deadline, "never attached: {r}");
        tokio::time::sleep(Duration::from_millis(300)).await;
    };
    let block = r["block"].as_u64().unwrap();
    assert_eq!(d.state(block)["work"]["project"], "prj_1", "{r}");

    // The agent's own calls: "#12" is prj_1's.
    let agent = bridge_in(&d, Client::named("claude-code"), Some(block)).await;
    let read = call(&agent, "forge_read", json!({ "kind": "issue", "item": "#12" })).await;
    assert_eq!((read["issue"]["project"].as_str(), read["issue"]["number"].as_u64()), (Some("prj_1"), Some(12)));
    assert_eq!(read["issue"]["id"], ISS_12, "{read}");

    // A missing #N says where it looked, why, and how to look elsewhere.
    let why = refused(&agent, "forge_read", json!({ "kind": "issue", "item": "#99" })).await;
    assert!(why.contains("no #99 in Launch crew (prj_1)"), "{why}");
    assert!(why.contains("you were started on its issue #12"), "{why}");
    assert!(why.contains("pass project"), "{why}");
    // The lead, in no linked clone, looked in its personal project.
    let why = refused(&s, "forge_read", json!({ "kind": "issue", "item": "#99" })).await;
    assert!(why.contains("no #99 in Personal (prj_me)"), "{why}");
    // A named project still wins over the one it was started in.
    let why = refused(&agent, "forge_read", json!({ "kind": "issue", "item": "#12", "project": "prj_2" })).await;
    assert!(why.contains("no #12 in Other crew (prj_2)") && why.contains("the one you named"), "{why}");

    // Its environment says the project, for the `arugula issue` it runs.
    let said = call(&s, "wait", json!({ "pane": block, "until": "idle", "timeout": 20 })).await;
    assert!(said.to_string().contains("ENV ARUGULA_PROJECT=prj_1"), "{said}");

    s.cancel().await.unwrap();
    agent.cancel().await.unwrap();
}

/// A fake control for the tools that ask it (Arugula #549, #621): the
/// routes a joined daemon asks, grant reads that grant nothing, and agent
/// sessions to wait on.
#[derive(Clone, Default)]
struct FakeControl {
    /// The board grants read takes longer than `capabilities` waits.
    slow_boards: Arc<std::sync::atomic::AtomicBool>,
    /// How many more session waits to drop the connection of, as a proxy
    /// that cuts a long poll does.
    drop_waits: Arc<AtomicUsize>,
    /// Session waits asked, dropped or not.
    waits: Arc<AtomicUsize>,
}

async fn fake_control(f: FakeControl) -> String {
    use arugula_control_wire::{boards::AGENT_BOARD_REACH, chat::AGENT_ROOMS, sessions::AGENT_SESSIONS_WAIT};
    use axum::{
        Json, Router,
        extract::State,
        routing::{get, post},
    };
    async fn boards(State(f): State<FakeControl>) -> Json<Value> {
        if f.slow_boards.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_secs(6)).await;
        }
        Json(json!({ "projects": [] }))
    }
    async fn wait(State(f): State<FakeControl>, Json(b): Json<Value>) -> Json<Value> {
        f.waits.fetch_add(1, Ordering::SeqCst);
        if f.drop_waits.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1)).is_ok() {
            // Ends the connection without an answer (and without a panic
            // message): the daemon sees the request fail mid-flight.
            std::panic::resume_unwind(Box::new("dropped"));
        }
        let row = |settled: bool| json!({ "session": "ses_1", "state": "working", "settled": settled });
        match b["wait"].as_u64() {
            Some(0) => Json(json!({ "settled": [], "sessions": [row(false)] })),
            _ => Json(json!({ "settled": ["ses_1"], "sessions": [row(true)] })),
        }
    }
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .route(AGENT_ROOMS, get(|| async { Json(json!({ "reach": [] })) }))
        .route(arugula_control_wire::runs::AGENT_RUN_REACH, get(|| async { Json(json!({ "projects": [] })) }))
        .route(AGENT_BOARD_REACH, get(boards))
        .route(AGENT_SESSIONS_WAIT, post(wait))
        .route(
            "/api/daemon/sessions/ses_1",
            get(|| async { Json(json!({ "session": { "session": "ses_1", "state": "idle" } })) }),
        )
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

/// Arugula #549: when control doesn't answer the board grants read in
/// time, `capabilities` says the board tools are `unreachable`, to try
/// again, and not that a grant is missing; when control answers that
/// there is none, they're `not_granted`.
#[tokio::test(flavor = "multi_thread")]
async fn a_grants_read_control_didnt_answer_is_not_a_missing_grant() {
    let fake = FakeControl::default();
    let d = joined(fake_control(fake.clone()).await);
    let s = bridge(&d, Client::named("claude-code")).await;
    let status = |caps: &Value, tool: &str| {
        let all = caps["tool_status"].as_array().unwrap_or_else(|| panic!("no tool_status: {caps}"));
        all.iter().find(|t| t["tool"] == tool).cloned().unwrap_or_else(|| panic!("{tool} isn't said: {caps}"))
    };

    fake.slow_boards.store(true, Ordering::SeqCst);
    let caps = call(&s, "capabilities", json!({})).await;
    for tool in ["board_read", "board_write"] {
        let t = status(&caps, tool);
        assert_eq!(t["status"], "unreachable", "{t}");
        let note = t["note"].as_str().unwrap();
        assert!(note.contains("didn't answer in time") && note.contains("try again shortly"), "{note}");
        assert!(!note.contains("grants add"), "no grant to give: {note}");
    }
    // Threads were read, and grant nothing.
    assert_eq!(status(&caps, "post_thread")["status"], "not_granted", "{caps}");

    fake.slow_boards.store(false, Ordering::SeqCst);
    let caps = call(&s, "capabilities", json!({})).await;
    let t = status(&caps, "board_write");
    assert_eq!(t["status"], "not_granted", "{t}");
    assert!(t["note"].as_str().unwrap().contains("arugula grants add"), "{t}");
    s.cancel().await.unwrap();
}

/// Arugula #621: a long `wait` on agent sessions is many asks of
/// control; one whose connection drops is asked again, so the wait still
/// sees the turn finish, and a wait whose asks all fail runs out as
/// "still running", never as control being unreachable.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_wait_outlives_a_dropped_ask() {
    let fake = FakeControl::default();
    let d = joined(fake_control(fake.clone()).await);
    let s = bridge(&d, Client::named("claude-code")).await;

    fake.drop_waits.store(2, Ordering::SeqCst);
    let r = call(&s, "wait", json!({ "agent_session": "ses_1", "until": "done", "timeout": 60 })).await;
    assert_eq!(r["state"], "settled", "{r}");
    assert!(fake.waits.load(Ordering::SeqCst) >= 3, "two dropped asks, then the answer");

    fake.drop_waits.store(usize::MAX, Ordering::SeqCst);
    let r = call(&s, "wait", json!({ "agent_session": "ses_1", "until": "done", "timeout": 8 })).await;
    assert_eq!(r["state"], "still running", "{r}");
    let said = r["summary"].as_str().unwrap();
    assert!(said.contains("call wait with agent_session again") && said.contains("didn't answer"), "{said}");
    s.cancel().await.unwrap();
}

/// `capture` of a board block (Arugula #778) is the board's text, as
/// `board_read` prints it, from the MCP tool and the CLI's route alike; one
/// control can't give is one line saying why, and flags change nothing.
#[cfg(feature = "labs")]
#[tokio::test(flavor = "multi_thread")]
async fn capture_of_a_board_block_is_the_boards_text() {
    let d = Daemon::child_with(&[]);
    let keys = arugula_e2e::DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let url = fake_boards(FakeBoards::default()).await;
    let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
    let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();
    let s = bridge(&d, Client::named("claude-code")).await;
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while call_raw(&s, "board_read", json!({ "project": "prj_1" })).await.is_error == Some(true) {
        assert!(std::time::Instant::now() < deadline, "never joined");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let read = call(&s, "board_read", json!({ "board": "brd_1", "verbose": true })).await;
    let want = read["text"].as_str().unwrap().to_owned();
    assert!(want.starts_with("\"Launch\"\n") && want.contains("Next"), "{want}");

    let block = d.open_with(json!({ "type": "board", "config": { "board": "brd_1" } }));
    let path = format!("/api/panes/{block}/capture");
    assert_eq!(d.raw("GET", &path, None).1, want);
    // A terminal's flags don't apply to it, and aren't an error.
    let (status, text) = d.raw("GET", &format!("{path}?format=ansi&scope=scrollback"), None);
    assert_eq!((status, text), (200, want.clone()));
    let seen = call(&s, "read_output", json!({ "pane": block, "screen": true })).await;
    assert_eq!(seen["text"].as_str().unwrap(), want.trim_end());

    // A board control has no answer for: one line, no hang.
    let gone = d.open_with(json!({ "type": "board", "config": { "board": "brd_gone" } }));
    let text = d.raw("GET", &format!("/api/panes/{gone}/capture"), None).1;
    assert!(text.starts_with("Board brd_gone: can't read it: ") && text.trim_end().lines().count() == 1, "{text}");
    s.cancel().await.unwrap();
    drop(d);
}

/// A fake control's `POST /api/feedback`: each send it took.
async fn fake_feedback_control() -> (String, Arc<std::sync::Mutex<Vec<Value>>>) {
    let got: Arc<std::sync::Mutex<Vec<Value>>> = Default::default();
    let app = axum::Router::new()
        .route(
            arugula_control_wire::feedback::FEEDBACK,
            axum::routing::post(
                |axum::extract::State(got): axum::extract::State<Arc<std::sync::Mutex<Vec<Value>>>>,
                 axum::Json(v): axum::Json<Value>| async move {
                    got.lock().unwrap().push(v);
                    axum::Json(json!({ "id": "fbk_1", "shown": "F-7K2Q9X" }))
                },
            ),
        )
        .with_state(got.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (url, got)
}

/// `arugula feedback` as a person, or as an agent (CLAUDECODE set).
fn cli_feedback(d: &Daemon, agent: bool, args: &[&str]) -> std::process::Output {
    let mut cmd = Command::new(cli_bin());
    arugula_testkit::scrub_env(&mut cmd);
    cmd.env_remove("CLAUDECODE").env_remove("AI_AGENT").arg("--socket").arg(d.sock()).arg("feedback").args(args);
    if agent {
        cmd.env("CLAUDECODE", "1");
    }
    cmd.output().unwrap()
}

/// #1216: an agent's feedback through MCP carries its client, the
/// daemon's version and the session's last failed call; the CLI's says a
/// person or an agent; and the owner's switch takes the tool away and
/// refuses agents, never people.
#[tokio::test(flavor = "multi_thread")]
async fn feedback_goes_to_control_until_agents_are_turned_off() {
    let (url, got) = fake_feedback_control().await;
    let d = Daemon::child_env(&[], &[("ARUGULA_TELEMETRY_URL", url.as_str())]);
    let s = bridge(&d, Client::named("claude-code")).await;
    let listed = |tools: &[rmcp::model::Tool]| tools.iter().any(|t| t.name == "feedback");
    assert!(listed(&s.list_all_tools().await.unwrap()));
    // The instructions nudge an agent to it while it's listed (#1219).
    let nudged =
        |s: &Session| s.peer_info().and_then(|i| i.instructions.clone()).unwrap_or_default().contains("with feedback");
    assert!(nudged(&s));

    refused(&s, "read_file", json!({ "path": "/nonexistent/arugula-feedback" })).await;
    let v = call(
        &s,
        "feedback",
        json!({ "kind": "bug", "title": "read_file can't find it", "body": "I was reading a file." }),
    )
    .await;
    assert_eq!(v["summary"], "Sent to the Arugula team as feedback F-7K2Q9X. Thanks.", "{v}");
    assert_eq!(v["shown"], "F-7K2Q9X");
    let f = got.lock().unwrap()[0].clone();
    assert_eq!(
        (f["source"].as_str(), f["surface"].as_str(), f["kind"].as_str()),
        (Some("agent"), Some("mcp"), Some("bug"))
    );
    assert_eq!(f["agent"]["name"], "claude-code", "{f}");
    assert_eq!(f["agent"]["version"], "1", "{f}");
    assert!(f["context"]["version"].is_string() && f["context"]["os"].is_string(), "{f}");
    assert_eq!(f["context"]["failed"]["tool"], "read_file", "{f}");
    assert!(f["who"]["stamp"].is_object() && f["who"]["install"].is_string(), "unjoined: stamped, {f}");

    // The CLI: the first line is the title; a person, then an agent.
    let out = cli_feedback(&d, false, &["Love the panes\nThey never die.", "--kind", "praise"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains("F-7K2Q9X"));
    let out = cli_feedback(&d, true, &["Missing a thing", "--kind", "missing", "--title", "Wants a thing"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    {
        let got = got.lock().unwrap();
        assert_eq!((got[1]["source"].as_str(), got[1]["surface"].as_str()), (Some("person"), Some("cli")));
        assert_eq!(
            (got[1]["title"].as_str(), got[1]["body"].as_str()),
            (Some("Love the panes"), Some("They never die."))
        );
        assert_eq!((got[2]["source"].as_str(), got[2]["title"].as_str()), (Some("agent"), Some("Wants a thing")));
        assert_eq!(got[2]["agent"]["name"], "claude-code");
    }

    // The web client's page goes as the route, without its query.
    let v =
        d.post("/api/feedback", json!({ "kind": "idea", "title": "From the page", "route": "/settings?token=x#a" }));
    assert_eq!(v["shown"], "F-7K2Q9X", "{v}");
    assert_eq!(got.lock().unwrap()[3]["context"]["route"], "/settings");

    // Off: no tool, an agent's call and CLI send refused, a person's goes.
    d.put("/api/sharing", json!({ "agent_feedback": false }));
    assert!(!listed(&s.list_all_tools().await.unwrap()));
    let s2 = bridge(&d, Client::named("claude-code")).await;
    assert!(!nudged(&s2), "a new connection isn't told of a tool it doesn't have");
    s2.cancel().await.unwrap();
    let why = refused(&s, "feedback", json!({ "kind": "idea", "title": "x" })).await;
    assert!(why.contains("turned off"), "{why}");
    let out = cli_feedback(&d, true, &["An agent's"]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("turned off"));
    let out = cli_feedback(&d, false, &["A person's"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(got.lock().unwrap().len(), 5);
    s.cancel().await.unwrap();
}

/// A fake control with a log of five events, two to a page: `/api/daemon/events`
/// answers after its `after`, and records each `after` it was asked.
async fn events_control(asked: Arc<std::sync::Mutex<Vec<u64>>>) -> String {
    use axum::{
        Json, Router,
        extract::{Query, State},
        routing::{get, post},
    };
    use std::collections::HashMap;
    async fn events(
        State(asked): State<Arc<std::sync::Mutex<Vec<u64>>>>,
        Query(q): Query<HashMap<String, String>>,
    ) -> Json<Value> {
        let after: u64 = q["after"].parse().unwrap();
        asked.lock().unwrap().push(after);
        let last = (after + 2).min(5);
        let events: Vec<Value> = (after + 1..=last)
            .map(|s| {
                json!({
                    "id": format!("evt_{s}"), "seq": s, "type": "issue.closed", "v": 1, "source": "arugula",
                    "scope": { "team": "team_1", "project": "prj_1" }, "subject": "iss_1",
                    "actor": { "kind": "account", "id": "acc_1", "login": "jdoe" },
                    "at_ms": 1_763_500_000_000_i64, "recorded_ms": 1_763_500_000_000_i64,
                    "data": { "issue": "iss_1", "state": "closed" }, "key": format!("k{s}"),
                })
            })
            .collect();
        Json(json!({ "events": events, "next_after": last, "head": 5 }))
    }
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "daemon_auth": 2 })) }))
        .route("/api/daemon/trust", get(|| async { Json(json!({ "certs": [], "revocations": [] })) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", post(|| async { Json(json!({})) }))
        .route(
            arugula_control_wire::issues::AGENT_ISSUE_HOME,
            get(|| async { Json(json!({ "project": "prj_1", "name": "One" })) }),
        )
        .route(arugula_control_wire::events::AGENT_EVENTS, get(events))
        .with_state(asked);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// watch kind events pages a project's log from a saved cursor (#1985):
/// the tool's one schema says after is a number or text (it's digest's
/// cursor too), and events takes it either way, each read going on from
/// the last one's next_after.
#[tokio::test(flavor = "multi_thread")]
async fn watch_events_pages_from_a_cursor_given_as_a_number_or_text() {
    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    let url = events_control(asked.clone()).await;
    let d = Daemon::child_in(&[], &[], |state| {
        let keys = arugula_e2e::DeviceKeys::load_or_create(&state.join("daemon.key")).unwrap();
        let cert = arugula_e2e::Cert::new(&keys, "a1", arugula_e2e::Kind::Daemon, "test");
        let saved = json!({ "url": url, "trust": { "account": "a1", "root": keys.id() }, "cert": cert });
        std::fs::write(state.join("control.json"), saved.to_string()).unwrap();
    });
    let s = bridge(&d, Client::named("pager")).await;
    let tools = s.list_all_tools().await.unwrap();
    let watch = tools.iter().find(|t| t.name == "watch").expect("watch is listed");
    let after = &watch.input_schema["properties"]["after"];
    let types: Vec<&str> = after["anyOf"]
        .as_array()
        .unwrap_or_else(|| panic!("after is either: {after}"))
        .iter()
        .flat_map(|p| match &p["type"] {
            Value::Array(ts) => ts.iter().filter_map(Value::as_str).collect(),
            t => t.as_str().into_iter().collect::<Vec<_>>(),
        })
        .collect();
    assert!(types.contains(&"integer") && types.contains(&"string"), "{after}");

    let seqs = |v: &Value| -> Vec<u64> {
        v["events"].as_array().unwrap().iter().map(|e| e["seq"].as_u64().unwrap()).collect()
    };
    let first = call(&s, "watch", json!({ "kind": "events", "project": "prj_1", "after": 0 })).await;
    assert_eq!((seqs(&first), first["next_after"].as_u64()), (vec![1, 2], Some(2)), "{first}");
    // The saved cursor, as a client whose schema said string sends it.
    let cursor = first["next_after"].as_u64().unwrap().to_string();
    let second = call(&s, "watch", json!({ "kind": "events", "project": "prj_1", "after": cursor })).await;
    assert_eq!((seqs(&second), second["next_after"].as_u64()), (vec![3, 4], Some(4)), "{second}");
    // And as a number.
    let third = call(&s, "watch", json!({ "kind": "events", "project": "prj_1", "after": 4 })).await;
    assert_eq!((seqs(&third), third["more"].as_bool()), (vec![5], Some(false)), "{third}");
    assert_eq!(*asked.lock().unwrap(), [0, 2, 4]);
    // Text that isn't a number says what after is.
    let e =
        refused(&s, "watch", json!({ "kind": "events", "project": "prj_1", "after": "d1.1200.1796178186767" })).await;
    assert!(e.contains("the last read's next_after"), "{e}");
}
