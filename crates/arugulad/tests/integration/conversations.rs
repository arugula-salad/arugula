//! M33: Claude Code conversations as agent blocks, against a seeded
//! `$CLAUDE_CONFIG_DIR` and the fake ACP agent standing in for
//! `claude-agent-acp` (through `$ARUGULA_AGENTS_DIR`). Listing, opening
//! (no process), following the transcript, continuing (`session/resume`
//! with the imported session's settings and model), a restart, and a
//! session held by another process: continuing refused, forking allowed;
//! and one held in a pane, placed there by its parent processes (#81).
//! Under systemd, one held in a pane's scope, then by the block's own
//! agent (#82). And Continue here: `claude --resume` in a terminal pane,
//! with no adapter.

// Over the daemon's Unix socket; Windows gets its named pipe in M56 (#219).
#![cfg(unix)]

use crate::agentd;

use std::{path::PathBuf, time::Duration};

use agentd::*;
use serde_json::{Value, json};

struct Claude {
    root: PathBuf,
    /// `$CLAUDE_CONFIG_DIR`.
    dir: PathBuf,
    /// The conversations' folder.
    work: PathBuf,
    agents: PathBuf,
}

impl Drop for Claude {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Claude {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ilg-conv-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (dir, work, agents) = (root.join("claude"), root.join("work"), root.join("agents"));
        std::fs::create_dir_all(dir.join("sessions")).unwrap();
        std::fs::create_dir_all(&work).unwrap();
        // The fake agent as Claude Code's adapter.
        let bin = agents.join("claude/node_modules/.bin");
        std::fs::create_dir_all(&bin).unwrap();
        let shim = bin.join("claude-agent-acp");
        std::fs::write(&shim, format!("#!/bin/sh\nexec python3 {} \"$@\"\n", fake())).unwrap();
        std::fs::set_permissions(&shim, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        Self { root, dir, work, agents }
    }

    fn env(&self) -> Vec<(&'static str, String)> {
        vec![
            ("CLAUDE_CONFIG_DIR", self.dir.display().to_string()),
            ("ARUGULA_AGENTS_DIR", self.agents.display().to_string()),
        ]
    }

    fn transcript(&self, id: &str) -> PathBuf {
        let slug = self.work.display().to_string().replace(['/', '.'], "-");
        let d = self.dir.join("projects").join(slug);
        std::fs::create_dir_all(&d).unwrap();
        d.join(format!("{id}.jsonl"))
    }

    /// A terminal session: a prompt, a reply, a command and its output.
    fn seed(&self, id: &str, word: &str, entrypoint: &str) -> PathBuf {
        let cwd = self.work.display().to_string();
        let line = |v: Value| format!("{v}\n");
        let base = |t: &str, uuid: &str, parent: Option<&str>| {
            json!({ "type": t, "uuid": uuid, "parentUuid": parent, "sessionId": id, "cwd": cwd,
                    "gitBranch": "main", "entrypoint": entrypoint, "version": "2.1.288",
                    "timestamp": "2026-10-02T20:00:00.000Z", "isSidechain": false })
        };
        let mut text = String::new();
        let mut v = base("user", "u1", None);
        v["message"] = json!({ "role": "user", "content": format!("remember {word}") });
        text += &line(v);
        let mut v = base("assistant", "a1", Some("u1"));
        v["message"] = json!({ "id": "msg1", "role": "assistant", "model": "claude-haiku-4-5-20251001",
                               "content": [{ "type": "text", "text": "Noted." }] });
        text += &line(v);
        let mut v = base("assistant", "a2", Some("a1"));
        v["message"] = json!({ "id": "msg1", "role": "assistant", "model": "claude-haiku-4-5-20251001",
                               "content": [{ "type": "tool_use", "id": "toolu_1", "name": "Bash",
                                             "input": { "command": "echo hi", "description": "Say hi" } }] });
        text += &line(v);
        let mut v = base("user", "u2", Some("a2"));
        v["message"] = json!({ "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "toolu_1", "content": "hi" }] });
        text += &line(v);
        text += &line(json!({ "type": "ai-title", "aiTitle": format!("Remembering {word}"), "sessionId": id }));
        let p = self.transcript(id);
        std::fs::write(&p, text).unwrap();
        p
    }

    /// This test process holds `id`, as a running Claude Code would.
    fn hold(&self, id: &str) {
        let me = std::process::id();
        let out = std::process::Command::new("sh").args(["-c", PROC_START, "sh", &me.to_string()]).output().unwrap();
        let start = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        std::fs::write(
            self.dir.join(format!("sessions/{me}.json")),
            json!({ "pid": me, "sessionId": id, "procStart": start, "kind": "interactive",
                    "entrypoint": "cli", "status": "idle", "cwd": self.work })
            .to_string(),
        )
        .unwrap();
    }

    /// The fake agent, as Claude Code under claude-agent-acp, lists the
    /// session it has open in `sessions/`.
    fn adapter_holds(&self) {
        let shim = self.agents.join("claude/node_modules/.bin/claude-agent-acp");
        std::fs::write(&shim, format!("#!/bin/sh\nFAKE_ACP_CLAUDE_SESSIONS=1 exec python3 {} \"$@\"\n", fake()))
            .unwrap();
    }

    /// A command line for a pane: a fake Claude Code holding `id`, detached
    /// from the pane's processes (as one under tmux would be), so only its
    /// systemd scope says where it is. It runs until it's killed, or its
    /// session file goes (a failed test's cleanup).
    fn detached_in_pane(&self, id: &str) -> String {
        let script = self.root.join("claude-code.py");
        std::fs::write(
            &script,
            r#"import json, os, sys, time
if os.fork():
    sys.exit(0)
os.setsid()
me = os.getpid()
start = open(f"/proc/{me}/stat").read().rsplit(")", 1)[1].split()[19]
path = os.path.join(sys.argv[1], "sessions", f"{me}.json")
with open(path + ".tmp", "w") as f:
    json.dump({"pid": me, "sessionId": sys.argv[2], "procStart": start, "kind": "interactive",
               "entrypoint": "cli", "status": "idle", "cwd": os.getcwd()}, f)
os.rename(path + ".tmp", path)
while os.path.exists(path):
    time.sleep(0.1)
"#,
        )
        .unwrap();
        format!("python3 {} {} {id}; exec sleep 600", script.display(), self.dir.display())
    }
}

/// A process's start time (`$1`) as Claude Code writes it in
/// `~/.claude/sessions`: field 22 of its stat on Linux, `ps -o lstart` in
/// UTC on macOS.
const PROC_START: &str =
    r#"if [ -r /proc/$1/stat ]; then cut -d' ' -f22 /proc/$1/stat; else LC_ALL=C TZ=UTC ps -o lstart= -p $1; fi"#;

fn daemon(c: &Claude) -> Daemon {
    let env = c.env();
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    Daemon::child_env(&[], &env)
}

fn texts(s: &Value) -> Vec<String> {
    entries(s).iter().filter_map(|e| e["text"].as_str().map(str::to_owned)).collect()
}

fn last_reply(s: &Value) -> String {
    entries(s).iter().rev().find(|e| e["type"] == "agent").and_then(|e| e["text"].as_str()).unwrap_or("").to_owned()
}

fn conversations(d: &Daemon, q: &str) -> Vec<Value> {
    d.get(&format!("/api/conversations?{q}"))["conversations"].as_array().cloned().unwrap_or_default()
}

const ID: &str = "11111111-2222-4333-8444-555555555555";
const HELD: &str = "99999999-2222-4333-8444-555555555555";
const SCOPED: &str = "33333333-2222-4333-8444-555555555555";
const OTHER: &str = "77777777-2222-4333-8444-555555555555";

#[test]
fn a_conversation_opens_stopped_follows_and_continues() {
    let c = Claude::new("open");
    let path = c.seed(ID, "kestrel", "cli");
    c.seed(OTHER, "sparrow", "sdk-ts");
    let mut d = daemon(&c);

    // Listed: a terminal one, with its title and folder. An SDK run only
    // with `all`.
    let list = conversations(&d, "");
    assert_eq!(list.len(), 1, "{list:#?}");
    let one = &list[0];
    assert_eq!((one["id"].as_str(), one["source"].as_str()), (Some(ID), Some("terminal")));
    assert_eq!(one["title"], "Remembering kestrel");
    assert_eq!(one["first_prompt"], "remember kestrel");
    assert_eq!(one["cwd"], c.work.display().to_string());
    assert_eq!(one["block"], Value::Null);
    assert_eq!(conversations(&d, "all=1").len(), 2);
    assert_eq!(conversations(&d, "q=nothing-like-it").len(), 0);

    // Opened by a prefix: a stopped block with its transcript; nothing runs.
    let v = d.post("/api/conversations/open", json!({ "id": "11111111" }));
    let id = v["block"].as_u64().unwrap();
    assert_eq!(v["opened"], true);
    let s = d.state(id);
    assert_eq!(s["status"], "stopped", "{s}");
    assert_eq!(s["pid"], Value::Null);
    assert_eq!(s["import"]["continued"], false);
    assert_eq!(s["import"]["source"], "terminal");
    assert_eq!(s["title"], "Remembering kestrel");
    assert!(texts(&s).contains(&"remember kestrel".to_owned()), "{s}");
    let tool = last_tool(&s);
    assert_eq!(
        (tool["title"].as_str(), tool["status"].as_str(), tool["output"].as_str()),
        (Some("echo hi"), Some("completed"), Some("hi"))
    );
    // Opening it again is the same block, and the list says so.
    let again = d.post("/api/conversations/open", json!({ "id": ID }));
    assert_eq!((again["block"].as_u64(), again["opened"].as_bool()), (Some(id), Some(false)));
    assert_eq!(conversations(&d, "")[0]["block"], id);

    // It follows the transcript as it grows.
    let mut more = std::fs::read_to_string(&path).unwrap();
    more += &json!({ "type": "user", "uuid": "u3", "parentUuid": "u2", "sessionId": ID, "cwd": c.work,
                     "entrypoint": "cli", "message": { "role": "user", "content": "a later prompt" } })
    .to_string();
    more.push('\n');
    std::fs::write(&path, more).unwrap();
    d.wait_for("the new prompt", || texts(&d.state(id)).contains(&"a later prompt".to_owned()));

    // Continuing: the session resumes with its context, your settings and
    // CLAUDE.md, no hooks, and the model it had.
    d.call(id, "send", json!({ "text": "recall" }));
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.state(id);
    assert_eq!(last_reply(&s), "You said kestrel.", "{s}");
    assert_eq!(s["import"]["continued"], true);
    assert_eq!(s["session_id"], ID);
    assert!(texts(&s).contains(&"Continued in Arugula".to_owned()));
    assert!(d.state.join(format!("blocks/{id}/imported.json")).is_file());
    d.call(id, "send", json!({ "text": "meta" }));
    d.wait(id, "idle");
    let meta: Value = serde_json::from_str(last_reply(&d.state(id)).trim_start_matches("META ")).unwrap();
    assert_eq!(
        meta,
        json!({ "claudeCode": {
            "options": { "settingSources": ["user", "project", "local"], "settings": { "disableAllHooks": true } },
            // Arugula #2392: Claude Code's init, for its MCP servers' status.
            "emitRawSDKMessages": [{ "type": "system", "subtype": "init" }],
        } })
    );
    d.call(id, "send", json!({ "text": "model" }));
    d.wait(id, "idle");
    assert_eq!(last_reply(&d.state(id)), "Model: haiku");

    // A restart: what it had before it was continued, and since.
    d.stop();
    d.start();
    let s = d.state(id);
    let t = texts(&s);
    assert!(t.contains(&"remember kestrel".to_owned()) && t.contains(&"You said kestrel.".to_owned()), "{s}");
    assert_eq!(s["import"]["continued"], true);
    d.call(id, "send", json!({ "text": "recall" }));
    assert_eq!(d.wait(id, "idle"), "done");
    assert_eq!(last_reply(&d.state(id)), "You said kestrel.");
}

#[test]
fn a_held_conversation_is_forked_not_shared() {
    let c = Claude::new("held");
    let path = c.seed(HELD, "plover", "cli");
    c.hold(HELD);
    let d = daemon(&c);
    let list = conversations(&d, "live=1");
    assert_eq!(list.len(), 1, "{list:#?}");
    assert_eq!(list[0]["live"]["pid"], std::process::id());
    // "open in a terminal (pid N)", or the pane this test runs in.
    let place = list[0]["live"]["place"].as_str().unwrap();
    assert!(place.contains("terminal") || place.contains("pane %"), "{}", list[0]);

    // Continuing is refused while it's held, with where.
    let v = d.post("/api/conversations/open", json!({ "id": HELD, "then": "continue" }));
    let id = v["block"].as_u64().unwrap();
    assert!(v["error"].as_str().unwrap().contains("fork it instead"), "{v}");
    let s = d.state(id);
    assert_eq!(s["status"], "stopped");
    assert_eq!(s["import"]["held"]["pid"], std::process::id());
    let (status, body) = d.raw("POST", &format!("/api/blocks/{id}/call/send"), Some(json!({ "text": "recall" })));
    assert_eq!(status, 400, "{body}");

    // Forking: a new session with its history; the original untouched.
    let before = std::fs::read(&path).unwrap();
    d.call(id, "fork", json!({}));
    d.wait_for("the fork", || d.state(id)["session_id"].as_str().is_some_and(|s| s.starts_with("fork-")));
    d.wait_for("ready", || d.state(id)["status"] == "ready");
    d.call(id, "send", json!({ "text": "recall" }));
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.state(id);
    assert_eq!(last_reply(&s), "You said plover.", "{s}");
    assert!(texts(&s).iter().any(|t| t.starts_with("Forked into a new session")), "{s}");
    assert_eq!(s["import"]["held"], Value::Null, "the fork is the block's own");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    // Once the holder goes, the list says so.
    std::fs::remove_file(c.dir.join(format!("sessions/{}.json", std::process::id()))).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    assert!(conversations(&d, "live=1").is_empty());
}

#[test]
fn a_conversation_in_a_pane_says_which() {
    let c = Claude::new("pane");
    c.seed(HELD, "wren", "cli");
    let d = daemon(&c);
    // The pane's process registers as a Claude Code holding the session, as
    // the real one would. No systemd scope says where it is (test daemons
    // have none, nor does macOS): its parents do.
    let start = PROC_START.replace("$1", "$$");
    let file = c.dir.join("sessions/held.json");
    let cmd = format!(
        r#"s=$({start}); printf '{{"pid":%s,"sessionId":"{HELD}","procStart":"%s","kind":"interactive","entrypoint":"cli","status":"idle"}}' $$ "$s" > {f}.tmp && mv {f}.tmp {f} && exec sleep 60"#,
        f = file.display()
    );
    let pane = d.post("/api/run", json!({ "command": cmd }))["pane"].as_u64().unwrap();
    d.wait_for("the holder", || file.exists());
    let list = conversations(&d, "live=1");
    assert_eq!(list.len(), 1, "{list:#?}");
    assert_eq!(list[0]["live"]["pane"], pane, "{}", list[0]);
    assert_eq!(list[0]["live"]["place"], format!("open in pane %{pane}"));

    // Opened, its block says the same.
    let v = d.post("/api/conversations/open", json!({ "id": HELD, "then": "continue" }));
    assert!(v["error"].as_str().unwrap().contains(&format!("pane %{pane}")), "{v}");
}

/// Continue here: a terminal pane in the conversation's folder running
/// the person's own `claude --resume <id>`, with no adapter installed; the
/// pane that has it once it runs; and with its folder gone, nothing until
/// home is asked for, then there. The `claude` on the daemon's PATH is a
/// stand-in that writes down where it ran and what with, and holds the
/// session as the real one would.
#[test]
fn continue_here_resumes_in_a_terminal_in_its_folder() {
    let c = Claude::new("here");
    c.seed(ID, "kestrel", "cli");
    // No adapter: nothing to install, nothing it needs.
    std::fs::remove_dir_all(c.agents.join("claude")).unwrap();
    let bin = c.root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let (ran, held) = (c.root.join("ran"), c.dir.join("sessions/here.json"));
    let start = PROC_START.replace("$1", "$$");
    let fake = bin.join("claude");
    std::fs::write(
        &fake,
        format!(
            r#"#!/bin/sh
printf '%s|%s\n' "$(pwd -P)" "$*" >> {ran}
s=$({start}); printf '{{"pid":%s,"sessionId":"%s","procStart":"%s","kind":"interactive","entrypoint":"cli","status":"idle"}}' $$ "$2" "$s" > {f}.tmp && mv {f}.tmp {f}
sleep 60
"#,
            ran = ran.display(),
            f = held.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let mut env = c.env();
    env.push(("PATH", path));
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let d = Daemon::child_env(&[], &env);
    let work = c.work.display().to_string();
    // Where it ran, through any link (macOS' /tmp).
    let real = |p: &str| std::fs::canonicalize(p).unwrap().display().to_string();
    let work_real = real(&work);

    let v = d.post("/api/conversations/continue", json!({ "id": "11111111" }));
    let pane = v["pane"].as_u64().unwrap();
    assert_eq!(
        (v["opened"].as_bool(), v["conversation"].as_str(), v["cwd"].as_str()),
        (Some(true), Some(ID), Some(work.as_str())),
        "{v}"
    );
    assert_eq!(v["folder_gone"], Value::Null, "{v}");
    d.wait_for("claude --resume", || held.exists());
    assert_eq!(std::fs::read_to_string(&ran).unwrap(), format!("{work_real}|--resume {ID}\n"));
    // A terminal, not an agent block.
    assert_eq!(conversations(&d, "")[0]["block"], Value::Null);

    // Once it runs there, Continue here goes to that pane.
    d.wait_for("the pane holds it", || conversations(&d, "live=1").first().is_some_and(|c| c["live"]["pane"] == pane));
    let again = d.post("/api/conversations/continue", json!({ "id": ID }));
    assert_eq!((again["pane"].as_u64(), again["opened"].as_bool()), (Some(pane), Some(false)), "{again}");

    // The agent panel reads the conversation the pane runs from its
    // transcript, as a block's Markdown (Arugula #1591), and the same rev
    // again without it.
    let read = |rev: &str| d.get(&format!("/api/panes/{pane}/conversation?rev={rev}"));
    d.wait_for("the pane's conversation", || read("").get("session").and_then(Value::as_str) == Some(ID));
    let first = read("");
    let md = first["markdown"].as_str().unwrap_or_default();
    assert!(md.contains("## You\n\nremember kestrel") && md.contains("Noted.") && md.contains("`echo hi`"), "{first}");
    let rev = first["rev"].as_str().unwrap();
    let same = read(rev);
    assert_eq!((same["rev"].as_str(), same.get("markdown")), (Some(rev), None), "{same}");

    // Its folder gone (and the holder too): it says so and opens nothing,
    // then runs in home when asked.
    std::fs::remove_file(&held).unwrap();
    std::fs::remove_dir_all(&c.work).unwrap();
    let gone = d.post("/api/conversations/continue", json!({ "id": ID }));
    assert_eq!((gone["pane"].as_u64(), gone["folder_gone"].as_bool()), (None, Some(true)), "{gone}");
    assert_eq!(gone["cwd"], work);
    let home = d.post("/api/conversations/continue", json!({ "id": ID, "home": true }));
    let there = home["cwd"].as_str().unwrap().to_owned();
    assert!(home["pane"].as_u64().is_some_and(|p| p != pane) && there != work, "{home}");
    d.wait_for("claude --resume in home", || std::fs::read_to_string(&ran).unwrap().lines().count() == 2);
    let last = std::fs::read_to_string(&ran).unwrap().lines().last().unwrap().to_owned();
    assert_eq!(last, format!("{}|--resume {ID}", real(&there)));
}

/// Arugula #2075: Continue here runs the person's own `claude` where only
/// their rc file puts it on PATH, as nvm, fnm, volta, Homebrew's shellenv
/// or a hand-added `~/.local/bin` do: never the daemon's PATH, and a login
/// shell alone doesn't read `~/.zshrc`, nor `~/.bashrc` past its
/// interactive guard (Debian's `.profile` reads it, as here). An rc file
/// that talks on the terminal first (oh-my-zsh, compinit) still ends in
/// the conversation. Each shell skipped where it isn't installed.
#[test]
fn continue_here_finds_a_claude_only_the_rc_file_puts_on_path() {
    let bashrc = "case $- in *i*) ;; *) return;; esac\n";
    let noise = "echo '[oh-my-zsh] Would you like to update?'\necho 'compinit: insecure directories' >&2\n";
    let profile = "[ -n \"$BASH_VERSION\" ] && [ -f \"$HOME/.bashrc\" ] && . \"$HOME/.bashrc\"\n";
    for (shell, rc, first, login) in [("zsh", ".zshrc", noise, None), ("bash", ".bashrc", bashrc, Some(profile))] {
        if std::process::Command::new(shell).args(["-c", "true"]).status().is_err() {
            continue;
        }
        let c = Claude::new(&format!("rc-{shell}"));
        c.seed(ID, "plover", "cli");
        let (bin, home, ran) = (c.root.join("rcbin"), c.root.join("home"), c.root.join("ran"));
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let fake = bin.join("claude");
        std::fs::write(&fake, format!("#!/bin/sh\nprintf '%s\\n' \"$*\" >> {}\nexec sleep 60\n", ran.display()))
            .unwrap();
        std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        std::fs::write(home.join(rc), format!("{first}export PATH=\"{}:$PATH\"\n", bin.display())).unwrap();
        if let Some(profile) = login {
            std::fs::write(home.join(".profile"), profile).unwrap();
        }
        let mut env = c.env();
        env.extend([("HOME", home.display().to_string()), ("ZDOTDIR", home.display().to_string())]);
        let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let d = Daemon::child_shell_env(&format!("{shell} -l"), &env);
        let v = d.post("/api/conversations/continue", json!({ "id": ID }));
        assert_eq!(v["opened"].as_bool(), Some(true), "{shell}: {v}");
        let pane = v["pane"].as_u64().unwrap();
        d.wait_for(&format!("{shell}: claude --resume"), || {
            std::fs::read_to_string(&ran).is_ok_and(|r| r.ends_with('\n'))
        });
        assert_eq!(std::fs::read_to_string(&ran).unwrap(), format!("--resume {ID}\n"), "{shell}");
        let screen = d.get(&format!("/api/panes/{pane}/capture"));
        assert!(!screen.as_str().unwrap_or_default().contains("not found"), "{shell}: {screen}");
    }
}

/// Arugula #2330: Continue here's Claude Code is in front of a shell, as one
/// typed there would be: the pane reads as Claude Code without hooks, so
/// its permission prompt offers them (the `claude-hooks` chip), and once
/// they're in, Restart Claude stops it and starts it again in the same
/// pane. Run by itself, the shell `exec`d it: no agent in front, no chip,
/// and no shell to start it again in. The stand-in `claude` stays itself
/// (a script's argv), holds the session, and lets go of it on `^C`.
#[test]
fn continue_here_runs_claude_in_front_of_a_shell() {
    let c = Claude::new("front");
    c.seed(ID, "heron", "cli");
    std::fs::remove_dir_all(c.agents.join("claude")).unwrap();
    let bin = c.root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let (ran, held) = (c.root.join("ran"), c.dir.join("sessions/front.json"));
    let start = PROC_START.replace("$1", "$$");
    let fake = bin.join("claude");
    std::fs::write(
        &fake,
        format!(
            r#"#!/bin/sh
printf '%s\n' "$*" >> {ran}
s=$({start}); printf '{{"pid":%s,"sessionId":"%s","procStart":"%s","kind":"interactive","entrypoint":"cli","status":"idle"}}' $$ "$2" "$s" > {f}.tmp && mv {f}.tmp {f}
sleep 600 &
trap 'kill $!; rm -f {f}; exit 0' INT TERM
wait
"#,
            ran = ran.display(),
            f = held.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let mut env = c.env();
    env.push(("PATH", path));
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let d = Daemon::child_env(&[], &env);
    let info = |pane: u64| -> Value {
        d.get("/api/panes").as_array().unwrap().iter().find(|p| p["id"] == pane).cloned().unwrap_or_default()
    };
    let runs = || std::fs::read_to_string(&ran).unwrap_or_default().lines().count();

    let pane = d.post("/api/conversations/continue", json!({ "id": ID }))["pane"].as_u64().unwrap();
    d.wait_for("claude --resume", || held.exists());
    d.wait_for("Claude Code without hooks in front", || info(pane)["unhooked"] == true);
    d.wait_for("the pane holds it", || conversations(&d, "live=1").first().is_some_and(|c| c["live"]["pane"] == pane));
    let read = || d.get(&format!("/api/panes/{pane}/conversation"));
    d.wait_for("the pane's conversation", || read().get("session").and_then(Value::as_str) == Some(ID));

    let (status, body) = d.raw("POST", &format!("/api/panes/{pane}/restart-agent"), Some(json!({})));
    assert_eq!(status, 200, "{body}");
    d.wait_for("started again", || runs() == 2);
    assert_eq!(std::fs::read_to_string(&ran).unwrap(), format!("--resume {ID}\n--resume {ID}\n"));
    d.wait_for("in the same pane", || held.exists() && info(pane)["unhooked"] == true);
}

/// Under systemd (#82), where panes and agents run in scopes: a Claude Code
/// that left its pane's process tree (under tmux, say) is still placed in
/// the pane by its scope, and the block points there. Once it's gone and
/// the block continues it, the list credits the block's own agent.
#[test]
fn a_conversation_in_a_panes_scope_goes_to_the_pane_then_to_its_block() {
    let c = Claude::new("scoped");
    c.seed(SCOPED, "heron", "cli");
    c.adapter_holds();
    let env = c.env();
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let Some(d) = Daemon::service_env(&env) else { return };

    let pane = d.post("/api/run", json!({ "command": c.detached_in_pane(SCOPED) }))["pane"].as_u64().unwrap();
    d.wait_for("the pane's Claude Code", || !conversations(&d, "live=1").is_empty());
    let list = conversations(&d, "live=1");
    assert_eq!(list.len(), 1, "{list:#?}");
    let live = list[0]["live"].clone();
    assert_eq!((live["pane"].as_u64(), live["block"].as_u64()), (Some(pane), None), "{live}");
    assert_eq!(live["place"], format!("open in pane %{pane}"));
    let holder = live["pid"].as_u64().unwrap() as i32;
    let shell = d.get(&format!("/api/panes/{pane}/process"))["pid"].as_i64().unwrap() as i32;
    let mut up = vec![holder];
    while let Ok(stat) = std::fs::read_to_string(format!("/proc/{}/stat", up.last().unwrap())) {
        let ppid: i32 = stat.rsplit_once(')').unwrap().1.split_whitespace().nth(1).unwrap().parse().unwrap();
        if ppid <= 1 {
            break;
        }
        up.push(ppid);
    }
    assert!(!up.contains(&shell), "not under the pane's shell {shell}: {up:?}");

    // Opened: the block says where it's live (its Go to pane), and won't
    // continue it.
    let v = d.post("/api/conversations/open", json!({ "id": SCOPED, "then": "continue" }));
    let id = v["block"].as_u64().unwrap();
    assert!(v["error"].as_str().unwrap().contains(&format!("open in pane %{pane}")), "{v}");
    let held = &d.state(id)["import"]["held"];
    assert_eq!((held["pane"].as_u64(), held["place"].as_str()), (Some(pane), Some(&*format!("open in pane %{pane}"))));

    // It exits; the block continues it, and its own agent holds it now.
    nix::sys::signal::kill(nix::unistd::Pid::from_raw(holder), nix::sys::signal::Signal::SIGTERM).unwrap();
    d.post(&format!("/api/panes/{pane}/close"), json!({}));
    d.wait_for("the pane's Claude Code to go", || conversations(&d, "live=1").is_empty());
    d.wait_for("the block to see it", || d.state(id)["import"]["held"].is_null());
    d.call(id, "send", json!({ "text": "recall" }));
    assert_eq!(d.wait(id, "idle"), "done");
    let s = d.state(id);
    assert_eq!(last_reply(&s), "You said heron.", "{s}");
    assert_eq!(s["import"]["held"], Value::Null, "its own agent doesn't hold it against it");
    let list = conversations(&d, "live=1");
    assert_eq!(list.len(), 1, "{list:#?}");
    let live = &list[0]["live"];
    assert_eq!((live["block"].as_u64(), live["pane"].as_u64()), (Some(id), None), "{live}");
    assert_eq!(live["place"], format!("open in agent block %{id}"));
    assert_eq!(live["pid"], s["pid"]);
    assert_eq!(list[0]["block"], id);
    let cgroup = std::fs::read_to_string(format!("/proc/{}/cgroup", live["pid"])).unwrap();
    assert!(cgroup.contains(&format!("arugula-agent-{id}-")), "in its scope: {cgroup}");
}

/// #81, #83: a Code tab session of the desktop app, found where the app
/// keeps its records on this OS (`~/Library/Application Support/Claude` on
/// macOS, `~/.config/Claude` elsewhere). The record is a fixture with every
/// field S20 saw (`fixtures/conversations/desktop/local_session.json`,
/// values made up), since no Mac here has run a Code tab session yet. It
/// lists as desktop with the app's title (when the transcript has none),
/// and archiving it in the app hides it.
#[test]
fn a_desktop_session_lists_with_the_apps_title_from_where_the_app_keeps_it() {
    let c = Claude::new("desktop");
    // With no title of its own in the transcript (an ai-title would win).
    let t = c.seed(ID, "heron", "claude-desktop");
    let lines: Vec<String> = std::fs::read_to_string(&t)
        .unwrap()
        .lines()
        .filter(|l| !l.contains("ai-title"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&t, lines.concat()).unwrap();
    let home = c.root.join("home");
    let app = if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Claude")
    } else {
        home.join(".config/Claude")
    };
    let records = app.join("claude-code-sessions/acct/org");
    std::fs::create_dir_all(&records).unwrap();
    let fixture = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../arugulad-agent"))
        .join("tests/fixtures/conversations/desktop/local_session.json");
    let record = std::fs::read_to_string(fixture)
        .unwrap()
        .replace("{CLI_SESSION_ID}", ID)
        .replace("{CWD}", &c.work.display().to_string());
    let file = records.join("local_6fcca836-5454-466c-934e-bb917fea76f9.json");
    std::fs::write(&file, &record).unwrap();

    let mut env = c.env();
    env.push(("HOME", home.display().to_string()));
    env.push(("XDG_CONFIG_HOME", home.join(".config").display().to_string()));
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let d = Daemon::child_env(&[], &env);
    let list = conversations(&d, "");
    let one = list.iter().find(|v| v["id"] == ID).unwrap_or_else(|| panic!("{list:#?}"));
    assert_eq!(one["source"], "desktop", "{one}");
    assert_eq!(one["title"], "Fix the flaky port test", "{one}");

    std::fs::write(&file, record.replace("\"isArchived\": false", "\"isArchived\": true")).unwrap();
    d.wait_for("the archived session to go", || conversations(&d, "").iter().all(|v| v["id"] != ID));
}
