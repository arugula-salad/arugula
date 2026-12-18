//! The protocol side of agent blocks, without a process: frames in, state
//! out, and the same state again from the log.

use super::*;

fn frame(d: &str, m: Value) -> Vec<u8> {
    json!({ "t": 1000, "d": d, "m": m }).to_string().into_bytes()
}

/// A session with one turn that asked for permission, as the log has it.
fn log_lines() -> Vec<Vec<u8>> {
    vec![
        frame("note", json!({ "e": "spawn", "argv": ["fake"] })),
        frame("out", json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} })),
        frame(
            "in",
            json!({ "jsonrpc": "2.0", "id": 1, "result": { "protocolVersion": 1, "agentCapabilities": { "loadSession": true, "sessionCapabilities": { "resume": {} } }, "agentInfo": { "name": "fake", "version": "1" } } }),
        ),
        frame("out", json!({ "jsonrpc": "2.0", "id": 2, "method": "session/new", "params": { "cwd": "/" } })),
        frame("in", json!({ "jsonrpc": "2.0", "id": 2, "result": { "sessionId": "s1" } })),
        frame(
            "out",
            json!({ "jsonrpc": "2.0", "id": 3, "method": "session/prompt", "params": { "sessionId": "s1", "prompt": [{ "type": "text", "text": "make x" }] } }),
        ),
        frame(
            "in",
            json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "s1", "update": { "sessionUpdate": "usage_update", "cost": { "amount": 0.5, "currency": "USD" } } } }),
        ),
        frame(
            "in",
            json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "s1", "update": { "sessionUpdate": "tool_call", "toolCallId": "t1", "title": "touch x", "kind": "execute", "status": "pending", "rawInput": { "command": "touch x" } } } }),
        ),
        frame(
            "in",
            json!({ "jsonrpc": "2.0", "id": 0, "method": "session/request_permission", "params": { "sessionId": "s1", "toolCall": { "toolCallId": "t1", "name": "Bash", "title": "touch x", "kind": "execute", "rawInput": { "command": "touch x" } }, "options": [
                { "optionId": "allow-once", "name": "Yes", "kind": "allow_once" },
                { "optionId": "allow-with-updates", "name": "Yes, always", "kind": "allow_always" },
                { "optionId": "reject", "name": "No", "kind": "reject_once" } ] } }),
        ),
    ]
}

fn rebuilt() -> Inner {
    let mut inner = Inner::new(Config::default(), None);
    for l in log_lines() {
        inner.rebuild_line(&l);
    }
    inner
}

#[test]
fn the_log_rebuilds_what_is_outstanding() {
    let g = rebuilt();
    assert_eq!(g.cfg.session_id.as_deref(), Some("s1"));
    assert_eq!(g.next_id, 4, "ids after a restart don't collide");
    assert_eq!(g.prompt_id, Some(3));
    assert_eq!(g.ours.get(&3), Some(&Purpose::Prompt));
    assert_eq!(g.status, Status::Working);
    assert_eq!(g.pending.len(), 1);
    let p = &g.pending[0];
    assert_eq!((p.id.as_str(), p.tool.as_str(), p.title.as_str(), p.rpc.clone()), ("0", "Bash", "touch x", json!(0)));
    assert_eq!(p.options.len(), 3);
    assert_eq!(g.attention(), (Attention::NeedsInput, "wants to run touch x".into()));
    assert_eq!(g.t.entries.len(), 2);
}

#[test]
fn answering_clears_the_card_and_the_turn_reports_its_cost() {
    let mut g = rebuilt();
    let answer = json!({ "jsonrpc": "2.0", "id": 0, "result": { "outcome": { "outcome": "selected", "optionId": "allow-once" } } });
    g.on_out(&answer, 2000);
    assert!(g.pending.is_empty());
    assert_eq!(g.attention().0, Attention::Working);
    let u = |update: Value| json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "update": update } });
    g.on_in(
        &u(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "completed", "_meta": { "terminal_output": { "data": "ok" }, "terminal_exit": { "exit_code": 0 } } })),
        2100,
    );
    g.on_in(&u(json!({ "sessionUpdate": "usage_update", "cost": { "amount": 0.75, "currency": "USD" } })), 2200);
    let fx = g.on_in(
        &json!({ "jsonrpc": "2.0", "id": 3, "result": { "stopReason": "end_turn", "usage": { "totalTokens": 99 } } }),
        2300,
    );
    assert_eq!(fx, vec![Effect::TurnEnded]);
    assert_eq!(g.status, Status::Ready);
    let turn = g.turns.last().unwrap();
    assert_eq!((turn.cost, turn.stop.as_deref()), (Some(0.75), Some("end_turn")), "all of the first turn");
    assert_eq!(g.attention().0, Attention::Done);
    assert_eq!(g.t.tool("t1").unwrap().output, "ok");

    // A second turn's cost is its own delta.
    g.on_out(&json!({ "jsonrpc": "2.0", "id": 4, "method": "session/prompt", "params": { "prompt": [{ "type": "text", "text": "again" }] } }), 3000);
    g.on_in(&u(json!({ "sessionUpdate": "usage_update", "cost": { "amount": 1.0 } })), 3100);
    assert_eq!(g.turns.last().unwrap().cost, Some(0.25));
    g.on_in(&json!({ "jsonrpc": "2.0", "id": 4, "result": { "stopReason": "cancelled" } }), 3200);
    assert_eq!(g.attention().0, Attention::Idle, "a cancelled turn isn't news");
}

/// A turn that starts and ends between two publishes (a quick agent,
/// #277) still says it worked before it says it's done: `ops::prompt`
/// waits for a sign of work before it takes "done" for the end of its turn.
#[test]
fn a_turn_between_two_publishes_is_reported_working_then_done() {
    let mut g = Inner::new(Config::default(), None);
    for l in &log_lines()[..5] {
        g.rebuild_line(l);
    }
    let states = |n: Vec<(Attention, String)>| n.into_iter().map(|(a, _)| a).collect::<Vec<_>>();
    assert_eq!(states(g.news(true)), [Attention::Idle]);
    let prompt = |id: u64| json!({ "jsonrpc": "2.0", "id": id, "method": "session/prompt", "params": { "prompt": [{ "type": "text", "text": "hi" }] } });
    let ended = |id: u64| json!({ "jsonrpc": "2.0", "id": id, "result": { "stopReason": "end_turn" } });
    g.on_out(&prompt(3), 2000);
    g.on_in(&ended(3), 2001);
    assert_eq!(states(g.news(false)), [Attention::Working, Attention::Done]);
    assert_eq!(states(g.news(false)), [], "nothing new");
    // A turn published while it works: as before.
    g.on_out(&prompt(4), 3000);
    assert_eq!(states(g.news(false)), [Attention::Working]);
    g.on_in(&ended(4), 3001);
    assert_eq!(states(g.news(false)), [Attention::Done]);
    // After a restart, the turns it had aren't news.
    let mut again = Inner::new(Config::default(), None);
    for l in &log_lines()[..5] {
        again.rebuild_line(l);
    }
    again.on_out(&prompt(3), 2000);
    again.on_in(&ended(3), 2001);
    assert_eq!(states(again.news(true)), [Attention::Idle]);
}

#[test]
fn a_finished_tool_call_drops_its_card() {
    // Managoat refuses an unanswered request after 5 minutes, saying only
    // that the tool call failed.
    let mut g = rebuilt();
    g.on_in(
        &json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "update": { "sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "failed", "rawOutput": "User refused permission to run tool" } } }),
        5000,
    );
    assert!(g.pending.is_empty());
    assert_eq!(g.t.tool("t1").unwrap().text, "User refused permission to run tool");
}

#[test]
fn a_new_server_drops_what_the_old_one_had_open() {
    let mut g = rebuilt();
    g.rebuild_line(&frame("note", json!({ "e": "exit", "why": "exited with code 1" })));
    assert!(g.pending.is_empty() && g.ours.is_empty() && g.prompt_id.is_none());
    assert_eq!(g.status, Status::Exited);
    assert!(g.interrupted);
    assert_eq!(g.attention().0, Attention::NeedsInput);
    g.rebuild_line(&frame("note", json!({ "e": "spawn", "resume": true })));
    assert_eq!(g.status, Status::Starting);
    assert!(g.t.markdown().contains("The agent exited with code 1"));
}

#[test]
fn a_missing_adapter_is_said_once_and_kept_until_it_starts() {
    let mut g = rebuilt();
    let adapter = json!({ "kind": "claude", "state": "missing", "npm": "npm install --prefix ~/x/claude p@1" });
    g.rebuild_line(&frame(
        "note",
        json!({ "e": "exit", "why": "couldn't start: Claude Code's adapter isn't installed", "adapter": adapter }),
    ));
    assert_eq!(g.error.as_deref(), Some("the agent couldn't start: Claude Code's adapter isn't installed"));
    assert_eq!(g.adapter.as_ref(), Some(&adapter));
    // #335: its text says how to go on, where the page has Install.
    let fix = adapter_fix(&adapter, 7).unwrap();
    assert!(fix.contains("`arugula setup claude`"), "{fix}");
    assert!(fix.contains("`npm install --prefix ~/x/claude p@1`") && fix.contains("`arugula call %7 resume`"), "{fix}");
    let node = json!({ "kind": "codex", "state": "no_node", "npm": "npm i", "node_major": 20 });
    assert!(adapter_fix(&node, 7).unwrap().contains("install Node 20+"));
    assert!(adapter_fix(&json!({ "kind": "claude", "state": "installed" }), 7).is_none());
    assert_eq!(g.t.markdown().matches("couldn't start").count(), 1);
    g.rebuild_line(&frame("note", json!({ "e": "spawn", "resume": true })));
    assert!(g.adapter.is_none() && g.error.is_none());
    // Any other exit has none.
    g.rebuild_line(&frame("note", json!({ "e": "exit", "why": "exited with code 1", "adapter": null })));
    assert!(g.adapter.is_none());
}

#[test]
fn a_load_replay_is_merged_not_duplicated() {
    let mut g = rebuilt();
    g.rebuild_line(&frame("note", json!({ "e": "spawn", "resume": true })));
    g.on_out(&json!({ "jsonrpc": "2.0", "id": 10, "method": "session/load", "params": {} }), 1);
    let u = |update: Value| json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "update": update } });
    // Managoat's replay: no user messages, the tool finished, a new reply.
    g.on_in(
        &u(json!({ "sessionUpdate": "tool_call", "toolCallId": "t1", "title": "touch x", "status": "completed" })),
        2,
    );
    g.on_in(&u(json!({ "sessionUpdate": "agent_message_chunk", "messageId": "m9", "content": { "type": "text", "text": "Made x." } })), 2);
    assert_eq!(g.t.tool("t1").unwrap().status, "pending", "not applied until the load ends");
    let fx = g.on_in(&json!({ "jsonrpc": "2.0", "id": 10, "result": {} }), 3);
    assert_eq!(fx, vec![Effect::SessionOpen { fresh: false }]);
    assert_eq!(g.t.tool("t1").unwrap().status, "completed");
    let users = g.t.entries.iter().filter(|e| matches!(e, Entry::User { .. })).count();
    assert_eq!(users, 1);
    assert!(g.t.markdown().contains("Made x."));
}

#[test]
fn unknown_requests_are_refused_and_duplicates_ignored() {
    let mut g = rebuilt();
    let fx = g.on_in(&json!({ "jsonrpc": "2.0", "id": 7, "method": "fs/read_text_file", "params": {} }), 1);
    assert_eq!(fx, vec![Effect::Unsupported(json!(7), "fs/read_text_file".into())]);
    // The same request again (re-read after a crash) isn't a second card.
    let again = &log_lines()[8];
    g.rebuild_line(again);
    assert_eq!(g.pending.len(), 1);
}

#[test]
fn config_keeps_rules_but_not_the_first_prompt() {
    let cfg: Config = serde_json::from_value(json!({
        "agent": "claude", "cwd": "/src", "prompt": "hi", "model": "haiku",
        "allow": [{ "tool": "Bash", "title": "make" }]
    }))
    .unwrap();
    assert_eq!(cfg.prompt.as_deref(), Some("hi"));
    let saved = serde_json::to_value(&cfg).unwrap();
    assert_eq!(
        saved,
        json!({ "agent": "claude", "cwd": "/src", "model": "haiku", "allow": [{ "tool": "Bash", "title": "make" }] })
    );
}

/// #629: the person's title is in the saved config, and what the block
/// shows is that title, else the session's, however the updates arrive.
#[test]
fn a_title_the_person_gave_is_saved_and_outranks_the_session_s() {
    let cfg: Config = serde_json::from_value(json!({ "agent": "claude", "title": "Review lane" })).unwrap();
    let saved = serde_json::to_value(&cfg).unwrap();
    assert_eq!(saved, json!({ "agent": "claude", "title": "Review lane" }));
    let back: Config = serde_json::from_value(saved).unwrap();
    assert_eq!(back.title.as_deref(), Some("Review lane"));

    let mut inner = Inner::new(back, None);
    inner.rebuild_line(&frame(
        "in",
        json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "s1", "update": { "sessionUpdate": "session_info_update", "title": "Fix the parser" } } }),
    ));
    assert_eq!(inner.title.as_deref(), Some("Fix the parser"));
    assert_eq!(inner.shown_title().as_deref(), Some("Review lane"));
    inner.cfg.title = None;
    assert_eq!(inner.shown_title().as_deref(), Some("Fix the parser"));
}

/// Unix's layout. Windows's (#1178) is checked with Windows's rules on
/// any OS, in the adapters' `finds_node_the_windows_way`.
#[cfg(unix)]
#[test]
fn a_real_node_from_mise_not_its_shims() {
    let root = std::env::temp_dir().join(format!("ilg-node-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for v in ["20.1.0", "22.9.1", "22.23.3", "24.21.0"] {
        let bin = root.join(v).join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("node"), "").unwrap();
    }
    // Aliases mise keeps beside the versions are ignored.
    std::fs::create_dir_all(root.join("lts/bin")).unwrap();
    assert_eq!(crate::agent::adapters::mise_node(&root), Some(root.join("22.23.3/bin")));
    std::fs::remove_dir_all(root.join("22.9.1")).unwrap();
    std::fs::remove_dir_all(root.join("22.23.3")).unwrap();
    assert_eq!(crate::agent::adapters::mise_node(&root), Some(root.join("24.21.0/bin")));
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_prompt_queued_while_the_agent_is_down_survives_a_restart() {
    let mut inner = Inner::new(Config::default(), None);
    for l in [
        frame("note", json!({ "e": "exit", "why": "exited with code 1" })),
        frame("note", json!({ "e": "queue", "text": "whats this project?", "front": false })),
    ] {
        inner.rebuild_line(&l);
    }
    assert_eq!(
        inner.queue,
        [Queued { id: 0, text: "whats this project?".into(), images: vec![], by: None, mention: vec![], who: None }]
    );
    // Sending it takes it off, here as when it's rebuilt.
    inner.rebuild_line(&frame(
        "out",
        json!({ "jsonrpc": "2.0", "id": 3, "method": "session/prompt", "params": { "sessionId": "s1", "prompt": [{ "type": "text", "text": "whats this project?" }] } }),
    ));
    assert!(inner.queue.is_empty());
    inner.rebuild_line(&frame("note", json!({ "e": "queue", "text": "later", "front": false })));
    inner.rebuild_line(&frame("note", json!({ "e": "queue_clear" })));
    assert!(inner.queue.is_empty(), "cancel drops what's queued");
}

/// Arugula #2279: a queued message's id and sender come back from the log
/// as they were, and Send now's move with them, so a restart (the daemon's,
/// which rebuilds from the log, or the block's, #2289, which keeps the
/// queue) leaves Send now naming the same message, for the same person.
#[test]
fn queued_ids_and_senders_survive_a_rebuild() {
    let lines = [
        frame("note", json!({ "e": "queue", "text": "first", "front": false, "who": "owner" })),
        frame("note", json!({ "e": "queue", "text": "second", "front": false, "who": "tailnet:f@x", "by": "F" })),
        frame("note", json!({ "e": "queue", "text": "third", "front": false, "who": "owner" })),
        frame("note", json!({ "e": "interrupt", "id": 3, "stopped": true })),
    ];
    let rebuilt = || {
        let mut inner = Inner::new(Config::default(), None);
        for l in &lines {
            inner.rebuild_line(l);
        }
        inner.queue.iter().map(|q| (q.id, q.text.clone(), q.who.clone())).collect::<Vec<_>>()
    };
    let who = |w: &str| Some(w.to_owned());
    let want = [
        (3, "third".to_owned(), who("owner")),
        (1, "first".to_owned(), who("owner")),
        (2, "second".to_owned(), who("tailnet:f@x")),
    ];
    assert_eq!(rebuilt(), want);
    assert_eq!(rebuilt(), want, "the same every time it's rebuilt");
}

/// Frames as claude-agent-acp 0.81.2 sent them in S13: the tool call, its
/// questions, then the form.
fn question_lines() -> Vec<Vec<u8>> {
    let u = |update: Value| {
        frame("in", json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "update": update } }))
    };
    let meta = json!({ "claudeCode": { "toolName": "AskUserQuestion" } });
    let mut lines = log_lines()[..6].to_vec();
    lines.extend([
        u(json!({ "_meta": meta, "toolCallId": "toolu_1", "sessionUpdate": "tool_call", "name": "AskUserQuestion", "rawInput": {}, "status": "pending", "title": "Asking for your input", "kind": "other" })),
        u(json!({ "_meta": meta, "toolCallId": "toolu_1", "sessionUpdate": "tool_call_update", "rawInput": { "questions": [
            { "question": "Which colour?", "header": "Colour", "multiSelect": false, "options": [{ "label": "Red", "preview": "R" }, { "label": "Blue" }] }] } })),
        frame(
            "in",
            json!({ "jsonrpc": "2.0", "id": 0, "method": "elicitation/create", "params": { "mode": "form", "sessionId": "s1", "toolCallId": "toolu_1", "message": "Which colour?",
                "requestedSchema": { "type": "object", "properties": { "question_0": { "type": "string", "title": "Colour", "oneOf": [{ "const": "Red", "title": "Red" }, { "const": "Blue", "title": "Blue" }] }, "question_0_custom": { "type": "string", "title": "Other" } } } } }),
        ),
    ]);
    lines
}

#[test]
fn a_question_is_rebuilt_from_the_log_as_a_question_card() {
    let mut g = Inner::new(Config::default(), None);
    for l in question_lines() {
        g.rebuild_line(&l);
    }
    assert_eq!(g.asks.len(), 1);
    let a = &g.asks[0].ask;
    assert_eq!((a.id.as_str(), a.kind, a.tool_call_id.as_deref()), ("0", AskKind::Questions, Some("toolu_1")));
    assert_eq!(a.questions.as_ref().unwrap()[0]["options"][0]["preview"], "R", "from the tool call's input");
    assert_eq!(g.attention(), (Attention::NeedsInput, "Which colour?".into()));
    let md = g.t.markdown();
    assert!(md.contains("**Asked** `Asking for your input` (pending)\n\n- Colour: Which colour? (Red / Blue)"), "{md}");
    // Again (re-read after a crash): still one card.
    g.rebuild_line(&question_lines()[8]);
    assert_eq!(g.asks.len(), 1);
    // Answered: gone.
    g.on_out(
        &json!({ "jsonrpc": "2.0", "id": 0, "result": { "action": "accept", "content": { "question_0": "Red" } } }),
        2,
    );
    assert!(g.asks.is_empty());
    assert_eq!(g.attention().0, Attention::Working);
}

#[test]
fn the_agent_withdraws_its_question_and_links_close_when_complete() {
    let mut g = Inner::new(Config::default(), None);
    for l in question_lines() {
        g.rebuild_line(&l);
    }
    g.on_in(&json!({ "jsonrpc": "2.0", "method": "$/cancel_request", "params": { "requestId": 0 } }), 3);
    assert!(g.asks.is_empty());
    assert!(g.t.markdown().contains("_The question was withdrawn_"));

    // A form without a tool call is a form, whatever its fields.
    let form = json!({ "jsonrpc": "2.0", "id": 1, "method": "elicitation/create", "params": { "mode": "form", "message": "Order",
        "requestedSchema": { "type": "object", "properties": { "size": { "type": "string", "enum": ["S", "M"] } } } } });
    g.on_in(&form, 4);
    assert_eq!(g.asks[0].ask.kind, AskKind::Form);
    // The turn ending takes it with it.
    g.on_in(&json!({ "jsonrpc": "2.0", "id": 3, "result": { "stopReason": "cancelled" } }), 5);
    assert!(g.asks.is_empty());

    // A link: opening it accepts, and it waits for elicitation/complete.
    let url = json!({ "jsonrpc": "2.0", "id": 2, "method": "elicitation/create", "params": { "mode": "url", "message": "Sign in",
        "url": "https://example.com/x", "elicitationId": "e1" } });
    g.on_in(&url, 6);
    assert_eq!(g.attention(), (Attention::NeedsInput, "Sign in".into()));
    g.on_out(&json!({ "jsonrpc": "2.0", "id": 2, "result": { "action": "accept" } }), 7);
    assert!(g.asks[0].ask.accepted);
    assert!(g.open_ask().is_none(), "an opened link doesn't ask for you");
    g.on_in(&json!({ "jsonrpc": "2.0", "method": "elicitation/complete", "params": { "elicitationId": "e1" } }), 8);
    assert!(g.asks.is_empty());
}

#[test]
fn a_link_question_carries_only_a_web_link() {
    let mut g = Inner::new(Config::default(), None);
    let link = |id: u64, url: &str| {
        json!({ "jsonrpc": "2.0", "id": id, "method": "elicitation/create", "params": { "mode": "url",
            "message": "Sign in", "url": url, "elicitationId": format!("e{id}") } })
    };
    for (id, url) in [(1, "javascript:alert(1)"), (2, "file:///etc/passwd"), (3, " https://x.test"), (4, "smb://h/s")] {
        g.on_in(&link(id, url), id);
        assert_eq!(g.asks.last().unwrap().ask.url, None, "{url}");
    }
    for (id, url) in [(5, "https://example.com/x"), (6, "HTTP://example.com/")] {
        g.on_in(&link(id, url), id);
        assert_eq!(g.asks.last().unwrap().ask.url.as_deref(), Some(url));
    }
}

#[test]
fn a_member_s_agent_runs_as_its_session_and_keeps_its_runs_in_its_config() {
    let cfg: Config = serde_json::from_value(json!({
        "agent": "claude", "cwd": "/w/app",
        "chant": { "root": "/w", "member": "app", "agent": "app", "chant": "/w/node_modules/.bin/chant" }
    }))
    .unwrap();
    assert_eq!(session_env(&cfg), Some(("CHANT_AGENT".into(), "app".into())));
    // It's made again from layout.json as it was.
    assert_eq!(serde_json::to_value(&cfg).unwrap()["chant"]["agent"], "app");
    // A member the declaration binds no session to: no CHANT_AGENT.
    let mut none = cfg.clone();
    none.chant.as_mut().unwrap().agent = None;
    assert_eq!(session_env(&none), None);
    assert_eq!(session_env(&Config::default()), None);
}

#[test]
fn a_turn_s_run_id_is_rebuilt_from_the_log_and_carried_through_a_retry() {
    // Up to the prompt: "retry shortly" comes before the agent does anything.
    let mut g = Inner::new(Config::default(), None);
    for l in &log_lines()[..6] {
        g.rebuild_line(l);
    }
    // The block noted the turn's run when its prompt went.
    g.rebuild_line(&frame("note", json!({ "e": "run", "id": "arugula-1-1000" })));
    assert_eq!(g.turns.last().unwrap().run.as_deref(), Some("arugula-1-1000"));
    // Another note can't take it over.
    g.rebuild_line(&frame("note", json!({ "e": "run", "id": "other" })));
    assert_eq!(g.turns.last().unwrap().run.as_deref(), Some("arugula-1-1000"));

    // "Retry shortly": the prompt goes again as the same run.
    let fx = g.on_in(&json!({ "jsonrpc": "2.0", "id": 3, "error": { "message": "please retry shortly" } }), 2000);
    assert!(matches!(fx.as_slice(), [Effect::Retry(_)]));
    assert!(g.turns.is_empty());
    g.on_out(&json!({ "jsonrpc": "2.0", "id": 4, "method": "session/prompt", "params": { "prompt": [{ "type": "text", "text": "make x" }] } }), 7000);
    assert_eq!(g.turns.last().unwrap().run.as_deref(), Some("arugula-1-1000"));

    // A write chant refused is said in the transcript.
    g.rebuild_line(&frame(
        "note",
        json!({ "e": "run_failed", "verb": "end", "id": "arugula-1-1000", "message": "run-unknown: no run" }),
    ));
    assert!(g.t.markdown().contains("Couldn't record the end of run arugula-1-1000 in chant: run-unknown: no run"));
}

#[test]
fn a_turn_whose_result_is_in_but_prompt_is_held_is_not_working() {
    // #681: claude-agent-acp sends the result's `usage_update` (the one with
    // a cost), then holds the prompt's answer while background subagents live.
    let mut g = rebuilt();
    g.pending.clear();
    g.agent_info = json!({ "name": "@agentclientprotocol/claude-agent-acp" });
    let u = |update: Value| json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "update": update } });
    // Mid-turn usage has no cost; an autonomous cycle's names its origin.
    g.on_in(&u(json!({ "sessionUpdate": "usage_update", "used": 5, "size": 100 })), 2000);
    assert_eq!(g.attention(), (Attention::Working, "working".into()));
    g.on_in(
        &u(json!({ "sessionUpdate": "usage_update", "cost": { "amount": 1.0 }, "_meta": { "_claude/origin": { "kind": "task-notification" } } })),
        2100,
    );
    assert_eq!(g.attention().0, Attention::Working);
    g.on_in(&u(json!({ "sessionUpdate": "usage_update", "cost": { "amount": 1.0 } })), 2200);
    assert_eq!(g.attention(), (Attention::Idle, "waiting on a background task".into()));
    // Stray updates after it change nothing; a queued prompt is working again.
    g.on_in(&u(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "in_progress" })), 2300);
    assert_eq!(g.attention().0, Attention::Idle);
    // The answer, when it comes, ends the turn as it always did.
    g.on_in(&json!({ "jsonrpc": "2.0", "id": 3, "result": { "stopReason": "end_turn" } }), 2400);
    assert_eq!(g.attention().0, Attention::Done);
    assert!(!g.result_in);
}

#[test]
fn an_agent_woken_by_a_background_task_works_until_its_cycle_closes() {
    // #681: output outside any prompt is the adapter's own cycle; an
    // autonomous-origin usage_update (or a prompt of ours) ends it.
    let mut g = rebuilt();
    g.pending.clear();
    g.agent_info = json!({ "name": "@agentclientprotocol/claude-agent-acp" });
    g.on_in(&json!({ "jsonrpc": "2.0", "id": 3, "result": { "stopReason": "end_turn" } }), 2000);
    assert_eq!(g.attention().0, Attention::Done);
    let u = |update: Value| json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "update": update } });
    let chunk = u(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "back" } }));
    g.on_in(&chunk, 2100);
    assert_eq!(g.attention(), (Attention::Working, "working on a background task's result".into()));
    assert_eq!(g.status, Status::Ready, "no prompt is open");
    let close =
        u(json!({ "sessionUpdate": "usage_update", "_meta": { "_claude/origin": { "kind": "task-notification" } } }));
    g.on_in(&close, 2200);
    assert_eq!(g.attention().0, Attention::Done);
    // Only the claude adapter's frames count.
    g.autonomous_at = None;
    g.agent_info = json!({ "name": "fake-acp" });
    g.on_in(&chunk, 2400);
    assert_eq!(g.attention().0, Attention::Done);
}

#[test]
fn a_woken_cycle_holds_what_is_queued_until_it_ends() {
    // #716: a prompt sent into the adapter's own cycle is never answered, so
    // what's queued waits for the cycle's end, which says to send it. A new
    // server ends the cycle too.
    let mut g = rebuilt();
    g.pending.clear();
    g.agent_info = json!({ "name": "@agentclientprotocol/claude-agent-acp" });
    g.on_in(&json!({ "jsonrpc": "2.0", "id": 3, "result": { "stopReason": "end_turn" } }), 2000);
    let u = |update: Value| json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "update": update } });
    let chunk = u(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "back" } }));
    g.on_in(&chunk, 2100);
    assert!(g.autonomous_at.is_some());
    let close =
        u(json!({ "sessionUpdate": "usage_update", "_meta": { "_claude/origin": { "kind": "task-notification" } } }));
    assert_eq!(g.on_in(&close, 2200), vec![Effect::WokenEnded]);
    assert!(g.autonomous_at.is_none());
    g.on_in(&chunk, 2300);
    assert!(g.autonomous_at.is_some());
    g.on_note(&json!({ "e": "spawn", "argv": ["fake"] }), 2400);
    assert!(g.autonomous_at.is_none(), "the cycle went with its server");
    assert_eq!(g.turns.last().and_then(|t| t.ended_ms), Some(2400));
}

#[test]
fn a_turn_whose_result_came_as_a_task_notifications_is_let_go() {
    // #1455: after background shells, claude-agent-acp took the turn's
    // result for a task notification's and never answered the prompt. Quiet
    // after such a result, the turn is let go; its `cancelled` is its end.
    let mut g = rebuilt();
    g.pending.clear();
    g.live = true;
    g.agent_info = json!({ "name": "@agentclientprotocol/claude-agent-acp" });
    let u = |update: Value| json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "update": update } });
    let notified = u(json!({ "sessionUpdate": "usage_update", "cost": { "amount": 1.0 },
        "_meta": { "_claude/origin": { "kind": "task-notification" } } }));
    // The log's command ran.
    g.on_in(&u(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "completed" })), 1900);
    g.on_in(&notified, 2000);
    assert!(g.stray_at.is_some());
    assert_eq!(g.heard_ms, Some(2000));
    // More work: the turn goes on.
    let read = json!({ "sessionUpdate": "tool_call", "toolCallId": "t9", "title": "Read", "status": "completed" });
    g.on_in(&u(read), 2100);
    assert!(g.stray_at.is_none());
    g.on_in(&notified, 2200);
    // A title isn't work.
    g.on_in(&u(json!({ "sessionUpdate": "session_info_update", "title": "x" })), 2300);
    assert!(g.stray_at.is_some());
    assert_eq!(g.attention().0, Attention::Working);
    assert!(let_go(&mut g));
    assert!(g.let_go);
    g.on_in(&json!({ "jsonrpc": "2.0", "id": 3, "result": { "stopReason": "cancelled" } }), 2400);
    assert_eq!(g.last_stop.as_deref(), Some("end_turn"));
    assert_eq!(g.attention().0, Attention::Done);
    assert!(!g.let_go);
    // Busy and quiet: a tool call that started before the result and
    // hasn't finished (a long build) holds it.
    let mut g = rebuilt();
    g.pending.clear();
    g.live = true;
    g.agent_info = json!({ "name": "@agentclientprotocol/claude-agent-acp" });
    g.on_in(&u(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "completed" })), 1900);
    let build = json!({ "sessionUpdate": "tool_call", "toolCallId": "b1", "title": "just test", "kind": "execute", "status": "in_progress" });
    g.on_in(&u(build), 2000);
    g.on_in(&notified, 2100);
    assert!(g.tool_in_flight());
    assert!(!let_go(&mut g), "a tool call runs");
    g.on_in(&u(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "b1", "status": "completed" })), 2200);
    assert!(!g.tool_in_flight());
    assert!(g.stray_at.is_none(), "its end is work");
    // Not with a card open, or with the prompt's own result in (#606).
    let mut g = rebuilt();
    assert!(!let_go(&mut g), "a permission card is open");
    g.pending.clear();
    g.result_in = true;
    assert!(!let_go(&mut g));
}

/// M255: a follow-up is credited as it's sent, not as it's queued. Two
/// queued behind a turn are each named just before their own prompt (not
/// both at once, ahead of the turn they waited behind), and whose each is
/// survives a restart, in its queue note.
#[test]
fn a_queued_prompt_is_credited_to_its_author_as_it_is_sent() {
    let mut g = Inner::new(Config::default(), None);
    for l in &log_lines()[..5] {
        g.rebuild_line(l);
    }
    let q = |text: &str, by: &str| Queued {
        id: 0,
        text: text.into(),
        images: vec![],
        by: Some(by.into()),
        mention: vec![],
        who: None,
    };
    g.enqueue(&q("first", "Ada"), false);
    g.enqueue(&q("second", "Bo"), false);
    let said = |g: &Inner| -> Vec<String> {
        g.t.entries
            .iter()
            .filter_map(|e| match e {
                Entry::Note { text, .. } if text.starts_with("A follow-up") => Some(text.clone()),
                Entry::User { text, .. } => Some(format!("> {text}")),
                _ => None,
            })
            .collect()
    };
    assert!(said(&g).is_empty(), "nothing is said while they wait: {:?}", said(&g));

    // A restart: the queue comes back from the log with whose each is.
    let mut again = Inner::new(Config::default(), None);
    for l in &log_lines()[..5] {
        again.rebuild_line(l);
    }
    for (text, by) in [("first", "Ada"), ("second", "Bo")] {
        again.rebuild_line(&frame(
            "note",
            json!({ "e": "queue", "text": text, "images": [], "front": false, "by": by }),
        ));
    }
    assert_eq!(again.queue, g.queue);
    // An old queue note names nobody.
    again.rebuild_line(&frame("note", json!({ "e": "queue", "text": "third", "front": false })));
    assert_eq!(again.queue.back().map(|q| q.by.clone()), Some(None));

    for _ in 0..2 {
        let next = g.queue.front().cloned().unwrap();
        let blocks = vec![json!({ "type": "text", "text": next.text })];
        g.send_prompt(&next, blocks);
    }
    assert!(g.queue.is_empty(), "each sent prompt is taken off the queue");
    assert_eq!(said(&g), ["A follow-up from Ada", "> first", "A follow-up from Bo", "> second"]);

    // The owner's own prompt names nobody.
    let mine = Queued { id: 0, text: "mine".into(), images: vec![], by: None, mention: vec![], who: None };
    g.enqueue(&mine, false);
    g.send_prompt(&mine, vec![json!({ "type": "text", "text": "mine" })]);
    assert_eq!(said(&g).last().map(String::as_str), Some("> mine"));
    assert_eq!(said(&g).len(), 5);
}

/// #580: replies of one thread that wait together are one queued prompt with
/// all their tags, oldest first; another thread's wait their turn, and a
/// restart rebuilds the same queue from the log.
#[test]
fn replies_of_one_thread_in_the_queue_are_one_prompt_with_every_tag() {
    let mut g = Inner::new(Config::default(), None);
    for l in &log_lines()[..5] {
        g.rebuild_line(l);
    }
    let reply = |seq: i64, root: i64| {
        let thread = agent_mentions::MentionThread {
            root,
            head: format!("Thread {root}:"),
            line: format!("ada: reply {seq}"),
            tail: "(tail)".into(),
        };
        let tag = MentionTag { room: "ch_x".into(), seq, headline: String::new(), thread: Some(thread), watch: None };
        Queued { id: 0, text: format!("framed {seq}"), images: vec![], by: None, mention: vec![tag], who: None }
    };
    let seqs = |q: &Queued| q.mention.iter().map(|t| t.seq).collect::<Vec<_>>();
    for (seq, root) in [(11, 10), (21, 20), (12, 10)] {
        g.enqueue(&reply(seq, root), false);
    }
    assert_eq!(g.queue.len(), 2);
    assert_eq!(seqs(&g.queue[0]), [11, 12]);
    assert_eq!(g.queue[0].text, "Thread 10:\nada: reply 11\nada: reply 12\n\n(tail)");
    assert_eq!((seqs(&g.queue[1]), g.queue[1].text.as_str()), (vec![21], "framed 21"));

    // The same log, rebuilt, comes out the same.
    let mut again = Inner::new(Config::default(), None);
    for l in &log_lines()[..5] {
        again.rebuild_line(l);
    }
    for (seq, root) in [(11, 10), (21, 20), (12, 10)] {
        let q = reply(seq, root);
        again.rebuild_line(&frame(
            "note",
            json!({ "e": "queue", "text": q.text, "images": [], "front": false, "mention": q.mention[0].to_json() }),
        ));
    }
    assert_eq!(again.queue, g.queue);

    // Sending the first takes it off whole; the other thread stays.
    let next = g.queue.front().cloned().unwrap();
    g.send_prompt(&next, vec![json!({ "type": "text", "text": next.text })]);
    assert_eq!(g.queue.len(), 1);
    assert_eq!(seqs(&g.queue[0]), [21]);
}

/// Arugula #1339: a wake's prompt carries the tags of several threads. It
/// waits as one, a restart rebuilds it from the log with every tag, and a
/// reply to one of its threads waits apart rather than rewriting it.
#[test]
fn a_wakes_prompt_keeps_every_tag_and_no_reply_joins_it() {
    let mut g = Inner::new(Config::default(), None);
    for l in &log_lines()[..5] {
        g.rebuild_line(l);
    }
    let tag = |room: &str, seq: i64| {
        let thread = agent_mentions::MentionThread {
            root: seq,
            head: format!("Thread {seq}:"),
            line: format!("ada: {seq}"),
            tail: "(tail)".into(),
        };
        MentionTag { room: room.into(), seq, headline: String::new(), thread: Some(thread), watch: None }
    };
    let wake = Queued {
        id: 0,
        text: "2 messages came for you".into(),
        images: vec![],
        by: Some("Jake, Arugula".into()),
        mention: vec![tag("dm_staff", 5), tag("wch_red", 0)],
        who: None,
    };
    g.enqueue(&wake, false);
    let reply = Queued {
        id: 0,
        text: "framed 6".into(),
        images: vec![],
        by: None,
        mention: vec![tag("dm_staff", 5)],
        who: None,
    };
    g.enqueue(&reply, false);
    assert_eq!(g.queue, [wake.clone(), reply], "the reply waits apart");

    let mut again = Inner::new(Config::default(), None);
    for l in &log_lines()[..5] {
        again.rebuild_line(l);
    }
    let all: Vec<Value> = wake.mention.iter().map(MentionTag::to_json).collect();
    let logged =
        json!({ "e": "queue", "text": wake.text, "images": [], "front": false, "by": wake.by, "mentions": all });
    again.rebuild_line(&frame("note", logged));
    assert_eq!(again.queue.front(), Some(&wake), "rebuilt with every tag");
}

/// Arugula #215: a turn's result is its final message, exactly, though the
/// turn said a lot before it. As claude-agent-acp streams one long turn
/// (session 44abb505's shape): a status line, a tool, a plan, a question
/// answered on its card (whose answer comes back as a user chunk), the
/// build's tools, and the summary, whose chunks thoughts split. The turn
/// before it says nothing of this turn's.
#[test]
fn a_turns_result_is_its_last_message_only() {
    let u = |update: Value| {
        frame(
            "in",
            json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "s1", "update": update } }),
        )
    };
    let said = |id: &str, text: &str| {
        u(
            json!({ "sessionUpdate": "agent_message_chunk", "messageId": id, "content": { "type": "text", "text": text } }),
        )
    };
    let thought = |id: &str, text: &str| {
        u(
            json!({ "sessionUpdate": "agent_thought_chunk", "messageId": id, "content": { "type": "text", "text": text } }),
        )
    };
    let tool = |id: &str, title: &str| {
        [
            u(
                json!({ "sessionUpdate": "tool_call", "toolCallId": id, "title": title, "kind": "execute", "status": "pending" }),
            ),
            u(json!({ "sessionUpdate": "tool_call_update", "toolCallId": id, "status": "completed" })),
        ]
    };
    let prompt = |id: u64, text: &str| {
        frame(
            "out",
            json!({ "jsonrpc": "2.0", "id": id, "method": "session/prompt", "params": { "sessionId": "s1", "prompt": [{ "type": "text", "text": text }] } }),
        )
    };
    let ended = |id: u64| frame("in", json!({ "jsonrpc": "2.0", "id": id, "result": { "stopReason": "end_turn" } }));
    let mut lines = log_lines()[..5].to_vec();
    lines.extend([prompt(3, "hi"), said("msg_0", "Hello."), ended(3), prompt(4, "add the issue tools")]);
    lines.extend([said("msg_1", "Status: I'm checking the session tools."), thought("msg_1", "Where…")]);
    lines.extend(tool("toolu_1", "rg session"));
    lines.push(said("msg_2", "Status: I've finished investigating.\n\n**Plan**\n1. Add the tools."));
    lines.extend(tool("toolu_2", "AskUserQuestion"));
    lines.push(u(json!({ "sessionUpdate": "user_message_chunk", "content": { "type": "text", "text": "Go ahead." } })));
    lines.push(said("msg_3", "I'll start by finding the tool code."));
    lines.extend(tool("toolu_3", "cargo build"));
    lines.extend(tool("toolu_4", "git commit"));
    let before_summary = lines.len();
    lines.extend([
        thought("msg_4", "Summing up."),
        said("msg_4", "Done: the issue tools are in, "),
        thought("msg_4", "and the caveat."),
        said("msg_4", "committed on the branch.\n\nCaveat: the web page isn't updated."),
        u(json!({ "sessionUpdate": "usage_update", "used": 10, "size": 1000 })),
        ended(4),
    ]);
    let replay = |lines: &[Vec<u8>]| {
        let mut g = Inner::new(Config::default(), None);
        for l in lines {
            g.rebuild_line(l);
        }
        assert!(g.prompt_id.is_none() && g.turns.last().is_some_and(|t| t.ended_ms.is_some()), "the turn ended");
        g.t.last_message()
    };
    assert_eq!(
        replay(&lines).as_deref(),
        Some("Done: the issue tools are in, committed on the branch.\n\nCaveat: the web page isn't updated.")
    );
    // Ended on a tool, with nothing said after it: the message before it.
    let mut quiet = lines[..before_summary].to_vec();
    quiet.extend(tool("toolu_5", "git status"));
    quiet.push(ended(4));
    assert_eq!(replay(&quiet).as_deref(), Some("I'll start by finding the tool code."));
}

/// Arugula #215: a model word names one of the session's models (by value,
/// or the start of its name), and the state says the model it's on in
/// words, as claude-agent-acp names them.
#[test]
fn a_model_word_names_one_of_its_models() {
    let opts = json!([{ "id": "model", "currentValue": "default", "options": [
        { "value": "default", "name": "Default (recommended)", "description": "Opus" },
        { "value": "opus", "name": "Opus 5.5" },
        { "value": "claude-fable-5-1", "name": "Fable 5.1" },
        { "value": "sonnet", "name": "Sonnet 5.5" },
    ] }]);
    assert_eq!(model_value(&opts, "opus"), "opus");
    assert_eq!(model_value(&opts, "fable"), "claude-fable-5-1");
    assert_eq!(model_value(&opts, "Sonnet"), "sonnet");
    assert_eq!(model_value(&opts, "claude-sonnet-5-5"), "sonnet", "a model id, by its name");
    assert_eq!(model_value(&opts, "gpt-9"), "gpt-9", "not one: the agent takes it or says no");

    let mut g = rebuilt();
    let u = |update: Value| json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "update": update } });
    assert_eq!(g.model_name(), None);
    g.config_options = opts.clone();
    assert_eq!(g.model_name().as_deref(), Some("Opus"), "the adapter's default, as it says it is");
    g.on_in(
        &u(json!({ "sessionUpdate": "usage_update", "used": 5, "_meta": { "_claude/model": "claude-sonnet-5-5" } })),
        2000,
    );
    assert_eq!(g.model_name().as_deref(), Some("claude-sonnet-5-5"), "what it answers with, over what it says");
    let mut now = opts.clone();
    now[0]["currentValue"] = json!("opus");
    g.on_in(&u(json!({ "sessionUpdate": "config_option_update", "configOptions": now })), 2100);
    assert_eq!(g.model_name().as_deref(), Some("Opus 5.5"), "switched");
}

#[test]
fn the_adapters_window_from_a_result_is_the_sessions() {
    // #444: the transcript never says the window; claude-agent-acp's
    // result `usage_update` has the SDK's. Mid-turn ones may carry a guess.
    let mut g = rebuilt();
    let u = |update: Value| json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "update": update } });
    let result = json!({ "sessionUpdate": "usage_update", "used": 5, "size": 1_000_000, "cost": { "amount": 1.0 } });
    g.on_in(&u(result.clone()), 2000);
    assert_eq!(g.engine_window, None, "not claude-agent-acp's");
    g.agent_info = json!({ "name": "@agentclientprotocol/claude-agent-acp" });
    g.on_in(&u(json!({ "sessionUpdate": "usage_update", "used": 5, "size": 200_000 })), 2100);
    assert_eq!(g.engine_window, None, "a mid-turn update's size may be a guess");
    g.on_in(&u(result), 2200);
    assert_eq!(g.engine_window, Some(1_000_000));
}

/// codex-acp 2.1.0's `modes.availableModes`, as `session/new` answers.
const CODEX_MODES: [&str; 4] = ["read-only", "workspace-write", "agent", "agent-full-access"];

/// A Codex block asked for `mode`, its session open with `offered` as its
/// modes, and the mode put on, as `Effect::SessionOpen` does it.
fn codex_open(mode: &str, offered: &[&str]) -> Inner {
    let cfg: Config = serde_json::from_value(json!({ "agent": "codex", "permission_mode": mode })).unwrap();
    let mut g = Inner::new(cfg, None);
    g.on_note(&json!({ "e": "spawn", "argv": ["codex-acp"] }), 1000);
    g.on_out(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }), 1000);
    g.on_in(
        &json!({ "jsonrpc": "2.0", "id": 1, "result": { "protocolVersion": 1, "agentCapabilities": {}, "agentInfo": { "name": "@agentclientprotocol/codex-acp" } } }),
        1001,
    );
    g.on_out(&json!({ "jsonrpc": "2.0", "id": 2, "method": "session/new", "params": { "cwd": "/" } }), 1002);
    let modes: Vec<Value> = offered.iter().map(|id| json!({ "id": id, "name": id })).collect();
    g.on_in(
        &json!({ "jsonrpc": "2.0", "id": 2, "result": { "sessionId": "s1", "modes": { "availableModes": modes, "currentModeId": "agent" } } }),
        1003,
    );
    g.put_in_mode();
    g.status = Status::Ready;
    g
}

/// The mode ids that went out as `session/set_mode`.
fn asked_modes(g: &Inner) -> Vec<String> {
    let mut asked: Vec<_> =
        g.ours.values().filter_map(|p| if let Purpose::SetMode(m) = p { Some(m.clone()) } else { None }).collect();
    asked.sort();
    asked
}

/// One turn, to its end.
fn turn(g: &mut Inner) {
    let id = g.next_id;
    g.on_out(&json!({ "jsonrpc": "2.0", "id": id, "method": "session/prompt", "params": { "sessionId": "s1", "prompt": [{ "type": "text", "text": "hi" }] } }), 2000);
    g.on_in(&json!({ "jsonrpc": "2.0", "id": id, "result": { "stopReason": "end_turn" } }), 2100);
}

#[test]
fn auto_goes_to_codex_as_its_own_mode_and_the_turn_ends_done() {
    // #1584: `auto` isn't one of codex-acp's modes; `agent` is the one that
    // asks least with its sandbox on. The frame that went out says so.
    let mut g = codex_open("auto", &CODEX_MODES);
    assert_eq!(asked_modes(&g), ["agent"]);
    g.on_in(&json!({ "jsonrpc": "2.0", "id": 3, "result": {} }), 1004);
    assert_eq!(g.attention().0, Attention::Idle, "nothing has run yet");
    turn(&mut g);
    assert_eq!(g.attention().0, Attention::Done);
    assert!(g.error.is_none() && g.mode_warning.is_none());
}

#[test]
fn a_refused_mode_is_a_warning_and_a_finished_turn_still_reads_done() {
    // #1584: the refusal used to set `error`, and every turn after it read
    // needs_input.
    let mut g = codex_open("auto", &CODEX_MODES);
    g.on_in(&json!({ "jsonrpc": "2.0", "id": 3, "error": { "code": -32602, "message": "Invalid params" } }), 1004);
    assert!(g.error.is_none());
    assert_eq!(g.mode_warning.as_deref(), Some("Couldn't switch to permission mode agent: Invalid params"));
    assert!(
        matches!(g.t.entries.last(), Some(Entry::Note { text, .. }) if text == "Couldn't switch to permission mode agent: Invalid params")
    );
    assert_eq!(g.attention().0, Attention::Idle, "not needs_input before the first turn");
    turn(&mut g);
    assert_eq!(g.attention().0, Attention::Done);
}

#[test]
fn a_mode_codex_doesnt_offer_is_said_and_not_sent() {
    let g = codex_open("auto", &["read-only", "workspace-write"]);
    assert_eq!(asked_modes(&g), Vec::<String>::new(), "no blind set_mode");
    let said = "Permission mode auto isn't available for this agent: it offers read-only, workspace-write";
    assert_eq!(g.mode_warning.as_deref(), Some(said));
    assert!(matches!(g.t.entries.last(), Some(Entry::Note { text, .. }) if text == said));
    assert_eq!(g.attention().0, Attention::Idle);
    // And it's still there when the log is replayed.
    let mut again = Inner::new(Config::default(), None);
    again.on_note(&json!({ "e": "mode_unavailable", "mode": "auto", "why": "it offered no modes" }), 1);
    assert_eq!(
        again.mode_warning.as_deref(),
        Some("Permission mode auto isn't available for this agent: it offered no modes")
    );
}

#[test]
fn auto_never_becomes_codex_s_full_access() {
    // The grant from here never lifts Codex's own sandbox, whatever it offers.
    let all: Vec<String> = CODEX_MODES.iter().map(|m| (*m).to_owned()).collect();
    assert_eq!(agent_mode(Kind::Codex, "auto", &all).as_deref(), Ok("agent"));
    let no_agent: Vec<String> = ["read-only", "workspace-write", "agent-full-access"].map(String::from).to_vec();
    assert!(agent_mode(Kind::Codex, "auto", &no_agent).is_err());
    let g = codex_open("auto", &["read-only", "workspace-write", "agent-full-access"]);
    assert_eq!(asked_modes(&g), Vec::<String>::new());
}

#[test]
fn a_hosted_codex_session_s_full_access_is_codex_s_own() {
    // aru-115: a hosted session asks Codex for `full-access`; codex-acp
    // offers it as `agent-full-access`. Through the state machine, as sent.
    let g = codex_open("full-access", &CODEX_MODES);
    assert_eq!(asked_modes(&g), ["agent-full-access"]);
    // Not offered: said, not sent.
    let g = codex_open("full-access", &["read-only", "agent"]);
    assert_eq!(asked_modes(&g), Vec::<String>::new());
    assert!(g.mode_warning.is_some());
}

#[test]
fn claude_s_modes_go_through_as_they_are() {
    assert_eq!(agent_mode(Kind::Claude, "auto", &[]).as_deref(), Ok("auto"));
    assert_eq!(agent_mode(Kind::Claude, "yolo", &["default".into()]).as_deref(), Ok("yolo"));
    assert_eq!(agent_mode(Kind::Acp, "auto", &[]).as_deref(), Ok("auto"));
}

#[test]
fn a_codex_turn_with_no_mode_asked_for_ends_done() {
    let mut g = codex_open("auto", &CODEX_MODES);
    g.cfg.def.permission_mode = None;
    g.ours.clear();
    g.put_in_mode();
    assert_eq!(asked_modes(&g), Vec::<String>::new());
    turn(&mut g);
    assert_eq!(g.attention().0, Attention::Done);
}

#[test]
fn the_credential_is_said_where_the_agent_starts_and_again_when_it_changes() {
    // #1821: which one Claude Code signs in with, in the transcript and the
    // state, once per change (an adapter restarted on the same one is quiet).
    let mut g = Inner::new(Config::default(), None);
    let notes = |g: &Inner| {
        g.t.entries
            .iter()
            .filter_map(|e| if let Entry::Note { text, .. } = e { Some(text.clone()) } else { None })
            .collect::<Vec<_>>()
    };
    g.on_note(&json!({ "e": "credential", "credential": "Claude login" }), 1);
    g.on_note(&json!({ "e": "credential", "credential": "Claude login" }), 2);
    assert_eq!(notes(&g), ["Claude Code signs in with your Claude login"]);
    assert_eq!(g.credential.as_deref(), Some("Claude login"));
    g.on_note(&json!({ "e": "credential", "credential": "API key" }), 3);
    assert_eq!(
        notes(&g).last().map(String::as_str),
        Some("Claude Code signs in with an API key (ANTHROPIC_API_KEY), billed to its API account")
    );
    assert_eq!(notes(&g).len(), 2);
}
