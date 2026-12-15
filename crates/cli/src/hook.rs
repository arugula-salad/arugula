//! Claude Code's hooks for team answers (M29).
//!
//! `arugula hook` takes any hook event on stdin. A `PermissionRequest`
//! (a tool asking to run) becomes an approval card beside the pane, on
//! every client and as a push, and waits: the card's allow, allow always
//! (one of Claude Code's own suggestions) or deny is printed for Claude
//! Code. Claude Code shows its own dialog at the same time, and a "Yes"
//! there never reaches the hook (S18), so every other event (`PreToolUse`,
//! `PostToolUse`, `PostToolUseFailure`, `UserPromptSubmit`) is passed to
//! the daemon, which closes a card the terminal answered first; "No" or Esc
//! there stops the hook, which withdraws its card. AskUserQuestion is left
//! to `arugula ask` (M6c). `StopFailure` (a turn that ended on an API, auth
//! or credit error) is passed on too: a room's mention that turn took says
//! so in its room (Arugula #1822).
//!
//! `arugula inbox` is a background (`asyncRewake`) hook on `Stop` and
//! `SessionStart`: it waits for a follow-up someone sends the agent, and
//! exits 2 with it, which wakes Claude Code and runs it as the next
//! instruction. It never types into the prompt, so it never mixes with
//! what the driver has half typed. A session nobody drives (`claude -p`,
//! the Agent SDK) gets no follow-ups, so `inbox` leaves it at once: Claude
//! Code waits for a SessionStart hook before a headless session's first
//! turn, so waiting there would hold `claude -p` for the hook's timeout
//! (#124). Claude Code ends a waiter at that timeout (a week), and nothing
//! waits again until the session's next turn: a mention for it meanwhile
//! is held behind a card on the pane, and says `queued` (Arugula #2022).
//!
//! On `SessionStart` (startup, resume, `/clear` and compaction alike),
//! `arugula hook` adds context instead: where the daemon answers, it prints
//! `flags::ISSUES_STEERING` as `additionalContext`, so Claude Code files a
//! new issue in Arugula, not on GitHub, and `flags::DOCS_STEERING` before
//! it, so a report is a Doc, not an Artifact (#1486; everyone's since Docs
//! left Labs, native #204, unless an older daemon still has them off). The
//! issues sentence only once the machine has joined Arugula cloud, as in
//! MCP's instructions: before, it would send an agent to tools it can't
//! reach (Arugula #1403). It asks the daemon for at most [`FLAGS_WAIT`],
//! because Claude Code waits for SessionStart hooks before a headless
//! session's first turn. A `PreToolUse` of Bash that runs `gh issue
//! create` on a joined machine gets the issues sentence again as its
//! context (the daemon asked only for that command, for as long): it
//! doesn't stop the command, which may be what the user asked for. A
//! `PostToolUse` in a session a person drives also takes a mention that's
//! waiting (#644), as `additionalContext`.
//!
//! Outside an Arugula pane all of them do nothing. Nor do they in an editor
//! or the desktop app started from one, which inherits its `ARUGULA_PANE`
//! (Arugula #469): each sends its own pid, and the daemon takes the pane
//! only when that process is in front of it ([`HOOK_PID`]).

use std::{
    io::{Read, Write},
    time::{Duration, Instant},
};

use serde_json::Value;

use arugula_proto::{
    api::{
        Empty, FollowUpAck, HOOK_ACKS, HOOK_MENTIONS_TOLD, HOOK_PID, HOOK_TAKES_MENTION, HookAnswer, InboxAnswer,
        PermitAnswer,
    },
    flags::{DOCS_STEERING, ISSUES_STEERING, MENTIONS_STEERING},
    hosts::ControlState,
    op::ops::{FlagsList, HostGet, PaneFollowUpAck, PaneInbox, PanePermit},
};

use crate::http::{Target, call, request, request_op, send_op};

/// How long to keep asking a daemon that doesn't answer before leaving the
/// permission to the terminal.
const GIVE_UP: Duration = Duration::from_secs(60);

/// The longest the hook waits for each thing it asks the daemon, but a
/// permission: `SessionStart`'s flags, and every other event's post. A
/// session must never wait on Arugula.
const FLAGS_WAIT: Duration = Duration::from_secs(2);

/// The pane and the hook's input, unless this is outside a pane, or the
/// plugin's copy (`command` is the hook's) of one settings.json has too
/// (#229). The input carries this process's id ([`HOOK_PID`]): the pane
/// comes from the environment, which an app started from the pane inherits,
/// so the daemon takes it only from a process in front of the pane.
fn stdin_hook(command: &str) -> Option<(u32, Value)> {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let pane = crate::util::env_pane()?;
    let mut hook: Value = serde_json::from_str(&input).ok()?;
    if crate::hooks::plugin_copy_stands_aside(command, hook["hook_event_name"].as_str()) {
        return None;
    }
    hook.as_object_mut()?.insert(HOOK_PID.into(), std::process::id().into());
    Some((pane, hook))
}

/// `arugula hook`: always exits 0; prints a decision only for a
/// permission someone answered on a card, the Doc (where `docs` is on) and,
/// once joined, issues context on `SessionStart`, and, once joined, the
/// issues context before a `gh issue create`.
pub fn run(sock: Target) -> i32 {
    let Some((pane, hook)) = stdin_hook("arugula hook") else { return 0 };
    if hook["hook_event_name"] == "SessionStart" {
        let driven = session_driven();
        if let Some(out) = session_start(&sock, FLAGS_WAIT, driven) {
            let mut stdout = std::io::stdout().lock();
            let _ = writeln!(stdout, "{out}");
            let _ = stdout.flush();
            if driven {
                say_mentions_told(&sock, pane, hook, FLAGS_WAIT);
            }
        }
        return 0;
    }
    if hook["hook_event_name"] != "PermissionRequest" {
        if let Some(out) = pre_tool_use(&hook, || joined(&sock).recv_timeout(FLAGS_WAIT).ok().flatten()) {
            let mut stdout = std::io::stdout().lock();
            let _ = writeln!(stdout, "{out}");
            let _ = stdout.flush();
        }
        let asks = session_driven() && hook["hook_event_name"] == "PostToolUse";
        let mut hook = hook;
        if asks {
            hook[HOOK_TAKES_MENTION] = true.into();
            hook[HOOK_ACKS] = true.into();
        }
        let answer = post_hook(&sock, pane, hook, FLAGS_WAIT).filter(|_| asks);
        let id = answer.as_ref().and_then(|a| a.follow_up.as_ref()).and_then(|f| f.id);
        if let Some(out) = answer.and_then(mention_context) {
            let mut stdout = std::io::stdout().lock();
            let _ = writeln!(stdout, "{out}");
            let _ = stdout.flush();
            drop(stdout);
            if let Some(id) = id {
                ack(&sock, pane, id, FLAGS_WAIT);
            }
        }
        return 0;
    }
    if hook["tool_name"].as_str().is_none_or(|t| t == arugula_proto::ask::ASK_USER_QUESTION) {
        return 0;
    }
    crate::ask::withdraw_on_signals(sock.clone(), pane, None);
    let mut failing_since: Option<Instant> = None;
    loop {
        match request_op::<PanePermit>(&sock, &pane, &hook) {
            Ok(res) if res.status == 503 => {}
            Ok(res) => {
                let Ok(answer) = res.parse::<PermitAnswer>() else { return 0 };
                if let PermitAnswer::Allow { output } | PermitAnswer::Deny { output } = answer {
                    let mut out = std::io::stdout().lock();
                    let _ = writeln!(out, "{output}");
                    let _ = out.flush();
                }
                return 0;
            }
            Err(_) => {}
        }
        let since = *failing_since.get_or_insert_with(Instant::now);
        if since.elapsed() > GIVE_UP {
            eprintln!("arugula hook: the daemon isn't answering; answer in the terminal");
            return 0;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// A follow-up's words as `arugula inbox` gives them to Claude Code.
fn follow_up_line(by: &arugula_proto::Driver, text: &str) -> String {
    let name = if by.name.is_empty() { "a teammate" } else { &by.name };
    format!("A follow-up from {name} (sent through Arugula): {text}")
}

/// What `PostToolUse` prints when a mention was waiting (#644): it reaches
/// the model with the tool's result, in the turn that's running.
fn mention_context(answer: HookAnswer) -> Option<Value> {
    let f = answer.follow_up?;
    Some(serde_json::json!({
        "hookSpecificOutput": { "hookEventName": "PostToolUse", "additionalContext": follow_up_line(&f.by, &f.text) }
    }))
}

/// What `SessionStart` prints, if the daemon answers within `wait`: Claude
/// Code's `additionalContext`, the Doc sentence, then the issues one once
/// the machine has joined (`joined`). Nothing when the daemon doesn't answer
/// in time, or answers something else, or there'd be nothing to say.
fn session_start(sock: &Target, wait: Duration, driven: bool) -> Option<Value> {
    let by = Instant::now() + wait;
    let joined = joined(sock);
    let docs = docs_on(sock, wait)?;
    let joined = joined.recv_timeout(by.saturating_duration_since(Instant::now())).ok().flatten();
    let context = [
        docs.then_some(DOCS_STEERING),
        joined.unwrap_or(false).then_some(ISSUES_STEERING),
        driven.then_some(MENTIONS_STEERING),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ");
    if context.is_empty() {
        return None;
    }
    Some(serde_json::json!({
        "hookSpecificOutput": { "hookEventName": "SessionStart", "additionalContext": context }
    }))
}

/// `f`, on a thread of its own, for at most `wait`, so that a daemon that
/// accepts and never answers still costs only `wait` (the thread ends with
/// the process). `None`: it didn't finish in time.
fn within<T: Send + 'static>(wait: Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(wait).ok()
}

/// Passes an event to the daemon (`/api/panes/N/hook`) for at most `wait`
/// (Arugula #1418), and its answer. `None`: it didn't answer in time, or
/// answered something else; the hook carries on as if there were no daemon.
fn post_hook(sock: &Target, pane: u32, hook: Value, wait: Duration) -> Option<HookAnswer> {
    let sock = sock.clone();
    within(wait, move || {
        let res = request(&sock, "POST", &format!("/api/panes/{pane}/hook"), Some(&hook));
        res.ok().and_then(|r| r.parse::<HookAnswer>().ok())
    })
    .flatten()
}

/// Tells the daemon this session heard [`MENTIONS_STEERING`] (#644), for at
/// most `wait`: a session must never wait on Arugula.
fn say_mentions_told(sock: &Target, pane: u32, mut hook: Value, wait: Duration) {
    hook[HOOK_MENTIONS_TOLD] = true.into();
    let _ = post_hook(sock, pane, hook, wait);
}

/// Tells the daemon the follow-up `id` is printed (#630), for at most
/// `wait`: one never acked is offered again, so a lost ack costs at most a
/// second copy, never the follow-up.
fn ack(sock: &Target, pane: u32, id: u64, wait: Duration) {
    let sock = sock.clone();
    within(wait, move || send_op::<PaneFollowUpAck>(&sock, &pane, &FollowUpAck { id }));
}

fn session_driven() -> bool {
    let env = |k| std::env::var(k).ok();
    driven(env("CLAUDE_CODE_SESSION_ATTENDED").as_deref(), env("CLAUDE_CODE_ENTRYPOINT").as_deref())
}

/// Whether this machine has joined Arugula cloud and is still in it, as
/// MCP's `joined` has it, asked on a thread of its own so it runs beside
/// [`docs_on`]: the caller waits on the answer. `None`: the daemon didn't
/// say (an older one, or for someone who isn't the owner), taken as not
/// joined.
fn joined(sock: &Target) -> std::sync::mpsc::Receiver<Option<bool>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let sock = sock.clone();
    std::thread::spawn(move || {
        let got = send_op::<HostGet>(&sock, &(), &Empty {}).and_then(|r| r.json());
        let _ = tx.send(got.ok().as_ref().and_then(ControlState::of_host).map(|c| c.state == "joined"));
    });
    rx
}

/// Whether the daemon has Docs, for at most `wait`. `None`: it didn't
/// answer. Every daemon since native #204 has them; an older one has them
/// where its `docs` flag is on.
fn docs_on(sock: &Target, wait: Duration) -> Option<bool> {
    let sock = sock.clone();
    let all = within(wait, move || call::<FlagsList>(&sock, &(), &Empty {}))?.ok()?;
    Some(!all.iter().any(|f| f.name == "docs" && !f.on))
}

/// What a `PreToolUse` prints: the issues sentence, as context, for a Bash
/// command that runs `gh issue create`, if `joined` (asked only then) says
/// the machine has joined Arugula cloud; not knowing is not joined (Arugula
/// #1403). It never decides.
fn pre_tool_use(hook: &Value, joined: impl FnOnce() -> Option<bool>) -> Option<Value> {
    if hook["hook_event_name"] != "PreToolUse" || hook["tool_name"] != "Bash" {
        return None;
    }
    if !files_a_github_issue(hook["tool_input"]["command"].as_str()?) || joined() != Some(true) {
        return None;
    }
    Some(serde_json::json!({
        "hookSpecificOutput": { "hookEventName": "PreToolUse", "additionalContext": ISSUES_STEERING }
    }))
}

/// Whether a shell command runs `gh issue create` (or its alias `new`).
fn files_a_github_issue(command: &str) -> bool {
    let words: Vec<&str> = command.split(|c: char| c.is_whitespace() || ";&|()".contains(c)).collect();
    words.windows(3).any(|w| w[0] == "gh" && w[1] == "issue" && matches!(w[2], "create" | "new"))
}

/// `arugula inbox`: exits 2 with a follow-up (Claude Code's
/// `asyncRewake` wakes the agent with it), or 0 when a newer waiter takes
/// over or there's nothing to wait for.
pub fn inbox(sock: Target) -> i32 {
    let Some((pane, mut hook)) = stdin_hook("arugula inbox") else { return 0 };
    if !session_driven() {
        return 0;
    }
    hook[HOOK_ACKS] = true.into();
    loop {
        match send_op::<PaneInbox>(&sock, &pane, &hook) {
            Ok(res) if res.status == 503 => {}
            Ok(res) if res.status >= 400 => return 0,
            Ok(res) => {
                let Ok(InboxAnswer::FollowUp { text, by, id }) = res.parse() else { return 0 };
                let mut err = std::io::stderr().lock();
                let _ = writeln!(err, "{}", follow_up_line(&by, &text));
                let _ = err.flush();
                drop(err);
                if let Some(id) = id {
                    ack(&sock, pane, id, FLAGS_WAIT);
                }
                return 2;
            }
            // The daemon is restarting: wait for the next one.
            Err(_) => {}
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Whether a person drives this Claude Code session, from what Claude Code
/// (2.1.289) sets in its hooks' environment. Seen on SessionStart and Stop
/// (#124):
///
/// | session | `CLAUDE_CODE_SESSION_ATTENDED` | `CLAUDE_CODE_ENTRYPOINT` |
/// |---|---|---|
/// | `claude` in a terminal | `1` | `cli` |
/// | `claude -p` | `0` | `sdk-cli` |
/// | the Agent SDK (TypeScript) | `0` | `sdk-ts` |
///
/// The hook's stdin doesn't tell them apart reliably (the interactive one
/// adds `model` and `scratchpad_dir`, which isn't a promise). `ATTENDED`
/// says it outright, so it wins; an older Claude Code without it falls back
/// to the entrypoint, where every SDK one starts `sdk-`. With neither, it's
/// taken as driven, which is how `inbox` behaved before.
fn driven(attended: Option<&str>, entrypoint: Option<&str>) -> bool {
    match attended {
        Some("0") => false,
        Some("1") => true,
        _ => !entrypoint.is_some_and(|e| e.starts_with("sdk-")),
    }
}

/// `arugula session-signal` (#396, #453): what the Claude Code mod in
/// `plugins/claude-code/hooks/live.ts` says about its session from inside it
/// (a `SessionSignal` on stdin), for the daemon to keep by Claude Code's
/// session id, with the pane optional. It adds the pane its environment
/// names (`ARUGULA_PANE`), if any, and its own pid: the daemon shows the
/// session on that pane only when this runs in the pane's foreground job.
/// With no pane it finds the daemon all the same (`ARUGULA_SOCK`, else the
/// default socket). Prints `{pane, session_id, cli_version, daemon_version,
/// context}` for the mod's status line, or `{error}`; exits 0 when the
/// daemon took it, 3 when there's nothing to key it by (no session id and
/// no pane), 1 when it didn't.
pub fn session_signal(sock: Target) -> i32 {
    use arugula_proto::{
        api::{ConversationSignal, SessionSignal, SessionSignaled},
        op::ops::{ConversationSessionSignal, PaneSessionSignal},
    };
    let mut input = String::new();
    let _ = std::io::stdin().take(1 << 20).read_to_string(&mut input);
    let say = |v: serde_json::Value| println!("{v}");
    let signal: SessionSignal = match serde_json::from_str(&input) {
        Ok(s) => s,
        Err(e) => {
            say(serde_json::json!({ "error": format!("not a session signal: {e}") }));
            return 1;
        }
    };
    let pane = crate::util::env_pane();
    let session = signal.session_id.clone().filter(|s| !s.is_empty());
    let by_pane = |signal: &SessionSignal| -> Option<anyhow::Result<SessionSignaled>> {
        pane.map(|p| call::<PaneSessionSignal>(&sock, &p, signal).map(|got| SessionSignaled { pane: Some(p), ..got }))
    };
    let got = match &session {
        Some(_) => {
            let req = ConversationSignal { signal: signal.clone(), pane, pid: Some(std::process::id()) };
            match crate::http::send_op::<ConversationSessionSignal>(&sock, &(), &req) {
                // A daemon from before #453 has no such route: its pane, as
                // it was.
                Ok(r) if matches!(r.status, 404 | 405) => match by_pane(&signal) {
                    Some(got) => got,
                    None => Err(anyhow::anyhow!("this Arugula daemon is too old to take a signal from outside a pane")),
                },
                Ok(r) => r.parse::<SessionSignaled>(),
                Err(e) => Err(e),
            }
        }
        None => match by_pane(&signal) {
            Some(got) => got,
            None => {
                say(serde_json::json!({ "error": "no session id, and not in an Arugula pane" }));
                return 3;
            }
        },
    };
    match got {
        Ok(got) => {
            say(serde_json::json!({
                "pane": got.pane,
                "session_id": session,
                "cli_version": env!("CARGO_PKG_VERSION"),
                "daemon_version": got.daemon_version,
                "context": got.context,
            }));
            0
        }
        Err(e) => {
            say(serde_json::json!({ "error": format!("{e:#}"), "cli_version": env!("CARGO_PKG_VERSION") }));
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{driven, files_a_github_issue, pre_tool_use};

    #[test]
    fn gh_issue_create_is_seen_wherever_it_is_in_the_command() {
        for c in [
            "gh issue create --title x --body-file b.md",
            "cd repo && gh issue create -t x",
            "gh issue new",
            "(gh issue create)",
        ] {
            assert!(files_a_github_issue(c), "{c}");
        }
        for c in ["gh issue view 12", "gh issue list", "gh pr create", "echo gh issue", "gh issues create"] {
            assert!(!files_a_github_issue(c), "{c}");
        }
    }

    #[test]
    fn only_bash_filing_a_github_issue_gets_the_issues_context() {
        let bash =
            |c: &str| json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": c } });
        let joined = || Some(true);
        let out = pre_tool_use(&bash("gh issue create -t x"), joined).expect("context");
        assert_eq!(out["hookSpecificOutput"]["additionalContext"], arugula_proto::flags::ISSUES_STEERING);
        assert_eq!(out["hookSpecificOutput"]["hookEventName"], "PreToolUse");
        assert!(out["hookSpecificOutput"].get("permissionDecision").is_none(), "it never decides");
        // The daemon is asked only for `gh issue create`.
        let unasked = || -> Option<bool> { panic!("asked the daemon") };
        assert!(pre_tool_use(&bash("gh issue view 3"), unasked).is_none());
        let mut post = bash("gh issue create");
        post["hook_event_name"] = json!("PostToolUse");
        assert!(pre_tool_use(&post, unasked).is_none());
        let mut other = bash("gh issue create");
        other["tool_name"] = json!("Write");
        assert!(pre_tool_use(&other, unasked).is_none());
    }

    /// Arugula #1403: an unjoined machine, or one whose daemon didn't say,
    /// isn't sent to native issues it can't file.
    #[test]
    fn gh_issue_create_on_an_unjoined_machine_gets_no_context() {
        let create = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "gh issue create" } });
        assert!(pre_tool_use(&create, || Some(false)).is_none(), "not joined");
        assert!(pre_tool_use(&create, || None).is_none(), "didn't say");
    }

    #[test]
    fn only_a_session_someone_drives_waits_for_follow_ups() {
        assert!(driven(Some("1"), Some("cli")), "a terminal claude");
        assert!(!driven(Some("0"), Some("sdk-cli")), "claude -p");
        assert!(!driven(Some("0"), Some("sdk-ts")), "the Agent SDK");
        assert!(!driven(Some("0"), Some("cli")), "attended wins");
        assert!(!driven(None, Some("sdk-py")), "an older SDK");
        assert!(driven(None, Some("cli")), "an older terminal claude");
        assert!(driven(None, None), "no word either way: wait, as before");
    }

    /// Arugula #1418: a daemon that accepts the hook's post and never
    /// answers holds Claude Code's tool call only for the hook's limit, and
    /// the hook carries on as if no daemon answered.
    #[cfg(unix)]
    #[test]
    fn a_daemon_that_never_answers_costs_only_the_limit() {
        use std::{os::unix::net::UnixListener, time::Instant};

        use super::{FLAGS_WAIT, Target, post_hook};

        let dir = std::env::temp_dir().join(format!("arugula-hook-hung-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sock");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for conn in listener.incoming() {
                held.push(conn);
            }
        });
        let hook = json!({ "hook_event_name": "PostToolUse", "tool_name": "Bash" });
        let started = Instant::now();
        let answer = post_hook(&Target::Socket(path), 1, hook, FLAGS_WAIT);
        let took = started.elapsed();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(answer.is_none(), "no answer, as if no daemon");
        assert!(took < FLAGS_WAIT + std::time::Duration::from_millis(500), "took {took:?}");
    }
}
