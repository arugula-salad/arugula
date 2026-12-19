//! Rules over screens captured from Claude Code 2.1 and Codex 0.155
//! (`fixtures/screens/*.txt`: the title on the first line, then the screen;
//! paths and prompts replaced), and over whole sessions recorded with their
//! timing for the replay agent (`fixtures/agents/*.cast`). Each is drawn in
//! a real terminal first, so the rules see what the daemon's engine would.

use std::time::{Duration, Instant};

use super::{AgentState, Debounce, Detection, agent};
use crate::{GhosttyEngine, VtEngine};

fn draw(name: &str) -> GhosttyEngine {
    let mut e = GhosttyEngine::new(100, 30);
    feed(&mut e, name);
    e
}

fn feed(e: &mut GhosttyEngine, name: &str) {
    let path = format!("{}/fixtures/screens/{name}.txt", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let (title, screen) = text.split_once('\n').unwrap();
    let title = title.strip_prefix("title: ").unwrap();
    e.feed(format!("\x1b]2;{title}\x07\x1b[2J\x1b[H").as_bytes());
    e.feed(screen.trim_end_matches('\n').replace('\n', "\r\n").as_bytes());
}

fn state(agent_id: &str, e: &GhosttyEngine) -> Option<(AgentState, &'static str, Option<String>)> {
    let d = agent(agent_id).unwrap().detect(&e.title(), &e.screen_lines())?;
    Some((d.state, d.rule, d.headline))
}

#[test]
fn claude_code_screens() {
    use AgentState::*;
    for (name, want) in [
        ("claude_idle", Idle),
        ("claude_working", Working),
        ("claude_working_title", Working),
        ("claude_done", Idle),
        ("claude_permission", Blocked),
        ("claude_trust", Blocked),
        ("claude_old_question_in_history", Idle),
        // The transcript view (Ctrl-O) hides the prompt box: only the
        // title says.
        ("claude_transcript", Idle),
        ("claude_transcript_working", Working),
    ] {
        let got = state("claude", &draw(name));
        assert_eq!(got.as_ref().map(|g| g.0), Some(want), "{name}: {got:?}");
    }
    let (_, rule, headline) = state("claude", &draw("claude_permission")).unwrap();
    assert_eq!(rule, "permission_prompt");
    assert_eq!(headline.as_deref(), Some("Claude Code asks to run `touch made-by-claude.txt`"));
    let (_, _, headline) = state("claude", &draw("claude_trust")).unwrap();
    assert_eq!(headline.as_deref(), Some("Claude Code asks whether to trust this folder"));
}

#[test]
fn codex_screens() {
    use AgentState::*;
    for (name, want) in [
        ("codex_idle", Idle),
        ("codex_working", Working),
        ("codex_working_status", Working),
        ("codex_done", Idle),
        ("codex_approval", Blocked),
        ("codex_trust", Blocked),
    ] {
        let got = state("codex", &draw(name));
        assert_eq!(got.as_ref().map(|g| g.0), Some(want), "{name}: {got:?}");
    }
    let (_, _, headline) = state("codex", &draw("codex_approval")).unwrap();
    assert_eq!(headline.as_deref(), Some("Codex asks to run `curl -sI https://example.com`"));
}

#[test]
fn a_blank_screen_says_nothing() {
    let e = GhosttyEngine::new(100, 30);
    assert_eq!(state("claude", &e), None);
    assert_eq!(state("codex", &e), None);
}

#[test]
fn only_the_live_bottom_counts() {
    // A permission prompt scrolled off into history, an idle prompt now.
    let mut e = draw("claude_permission");
    e.feed(&b"\r\n".repeat(40));
    feed(&mut e, "claude_idle");
    assert!(e.history_lines() > 0);
    assert_eq!(state("claude", &e).map(|s| s.0), Some(AgentState::Idle));
}

#[test]
fn agents_by_program() {
    assert_eq!(agent("claude").map(|a| a.id), Some("claude"));
    assert_eq!(agent("/home/me/.local/bin/codex").map(|a| a.id), Some("codex"));
    assert!(agent("aider").is_none());
}

#[test]
fn debounce_waits_out_startup_and_spinner_gaps() {
    use AgentState::*;
    let t0 = Instant::now();
    let at = |ms| t0 + Duration::from_millis(ms);
    let mut d = Debounce::new(t0);
    // Its banner, drawn in pieces: nothing yet.
    assert_eq!(d.see(at(100), Some(Idle)), None);
    assert!(d.pending());
    // Working shows at once.
    assert_eq!(d.see(at(1100), Some(Working)), Some(Working));
    assert!(!d.pending());
    // A gap between spinner frames isn't idle...
    assert_eq!(d.see(at(1200), Some(Idle)), None);
    assert!(d.pending());
    assert_eq!(d.see(at(1250), Some(Working)), None);
    // ...idle held over three looks 100 ms apart is.
    assert_eq!(d.see(at(2000), Some(Idle)), None);
    assert_eq!(d.see(at(2050), Some(Idle)), None);
    assert_eq!(d.see(at(2100), Some(Idle)), None);
    assert_eq!(d.see(at(2200), Some(Idle)), Some(Idle));
    // Blocked shows at once; can't-tell changes nothing.
    assert_eq!(d.see(at(3000), Some(Blocked)), Some(Blocked));
    assert_eq!(d.see(at(3100), None), None);
    assert_eq!(d.shown(), Some(Blocked));
    // Looked at rarely, idle held past the cap settles it.
    assert_eq!(d.see(at(4000), Some(Idle)), None);
    assert_eq!(d.see(at(4800), Some(Idle)), Some(Idle));
}

#[test]
fn debounce_holds_a_prompt_through_a_redraw() {
    use AgentState::*;
    let t0 = Instant::now();
    let at = |ms| t0 + Duration::from_millis(ms);
    let mut d = Debounce::new(t0);
    assert_eq!(d.see(at(1000), Some(Blocked)), Some(Blocked));
    // One look while the dialog is redrawn (Arugula #2406): neither it nor
    // the dialog back again is reported.
    assert_eq!(d.see(at(2000), Some(Working)), None);
    assert!(d.pending());
    assert_eq!(d.see(at(2100), Some(Blocked)), None);
    assert!(!d.pending());
    assert_eq!(d.shown(), Some(Blocked));
    // Answered: working held over three looks 100 ms apart is reported.
    assert_eq!(d.see(at(3000), Some(Working)), None);
    assert_eq!(d.see(at(3100), Some(Working)), None);
    assert_eq!(d.see(at(3200), Some(Working)), Some(Working));
    assert!(!d.pending());
    // Blocked from working, and working from idle, show at once.
    assert_eq!(d.see(at(4000), Some(Blocked)), Some(Blocked));
    // Answered, looked at rarely: working held past the cap settles it.
    assert_eq!(d.see(at(5000), Some(Working)), None);
    assert_eq!(d.see(at(5700), Some(Working)), Some(Working));
    assert_eq!(d.see(at(6000), Some(Idle)), None);
    assert_eq!(d.see(at(6100), Some(Idle)), None);
    assert_eq!(d.see(at(6200), Some(Idle)), Some(Idle));
    assert_eq!(d.see(at(6300), Some(Working)), Some(Working));
    // Left for one thing, then another: each has to be held on its own.
    assert_eq!(d.see(at(7000), Some(Blocked)), Some(Blocked));
    assert_eq!(d.see(at(7100), Some(Working)), None);
    assert_eq!(d.see(at(7200), Some(Working)), None);
    assert_eq!(d.see(at(7300), Some(Idle)), None);
    assert_eq!(d.see(at(7400), Some(Idle)), None);
    assert_eq!(d.see(at(7500), Some(Idle)), Some(Idle));
}

#[test]
fn debounce_reports_the_next_prompt_after_an_answer() {
    use AgentState::*;
    let t0 = Instant::now();
    let at = |ms| t0 + Duration::from_millis(ms);
    let mut d = Debounce::new(t0);
    assert_eq!(d.see(at(1000), Some(Blocked)), Some(Blocked));
    // Answered, and the next prompt up with nothing between (Arugula
    // #2407): it's reported again once it holds.
    d.answered();
    assert!(d.pending());
    assert_eq!(d.see(at(2000), Some(Blocked)), None);
    assert_eq!(d.see(at(2100), Some(Blocked)), None);
    assert_eq!(d.see(at(2200), Some(Blocked)), Some(Blocked));
    assert!(!d.pending());
    // ...and only once.
    assert_eq!(d.see(at(2300), Some(Blocked)), None);
    // Answered, working for 21 ms, the next prompt: an answer cleared Needs
    // you already, so working shows at once, and blocked after it.
    d.answered();
    assert_eq!(d.see(at(3000), Some(Working)), Some(Working));
    assert_eq!(d.see(at(3021), Some(Blocked)), Some(Blocked));
    // Answered, the old prompt looked at once more before it went: that
    // isn't held, so it isn't reported.
    d.answered();
    assert_eq!(d.see(at(4000), Some(Blocked)), None);
    assert_eq!(d.see(at(4010), Some(Working)), Some(Working));
    // Answering anything but a prompt changes nothing.
    d.answered();
    assert!(!d.pending());
    assert_eq!(d.see(at(5000), Some(Working)), None);
}

#[test]
fn debounce_reads_a_prompt_again_while_its_up() {
    use AgentState::*;
    let t0 = Instant::now();
    let at = |ms| t0 + Duration::from_millis(ms);
    let seen = |state, headline: Option<&str>| Detection { state, rule: "", headline: headline.map(str::to_owned) };
    let (choose, first) =
        (Some("Claude Code is waiting for you to choose"), Some("Claude Code asks to run `touch first.txt`"));
    let mut d = Debounce::new(t0);
    assert_eq!(d.look(at(1000), Some(&seen(Working, None))), Some((Working, None)));
    // Arugula #2409: the first look at a prompt lands while its dialog is
    // drawn, and reads it as some other one. It's reported at once.
    assert_eq!(d.look(at(1100), Some(&seen(Blocked, choose))), Some((Blocked, choose.map(Into::into))));
    assert!(!d.pending());
    // Drawn: what it says once that holds, and only once.
    assert_eq!(d.look(at(1200), Some(&seen(Blocked, first))), None);
    assert!(d.pending());
    assert_eq!(d.look(at(1300), Some(&seen(Blocked, first))), None);
    assert_eq!(d.look(at(1400), Some(&seen(Blocked, first))), Some((Blocked, first.map(Into::into))));
    assert!(!d.pending());
    assert_eq!(d.look(at(1500), Some(&seen(Blocked, first))), None);
    // A redraw looked at once, saying something else, isn't held.
    assert_eq!(d.look(at(1600), Some(&seen(Blocked, choose))), None);
    assert_eq!(d.look(at(1700), Some(&seen(Blocked, first))), None);
    assert!(!d.pending());
    assert_eq!(d.look(at(1800), Some(&seen(Blocked, choose))), None);
    assert_eq!(d.look(at(1900), Some(&seen(Idle, None))), None);
    assert_eq!(d.look(at(2000), Some(&seen(Blocked, choose))), None);
    assert_eq!(d.look(at(2100), Some(&seen(Blocked, first))), None);
    assert!(!d.pending());
}

#[test]
fn what_it_drew_during_the_grace_period_is_still_read() {
    // A dialog drawn at once, then nothing more printed: it wants a look
    // after the grace period, whenever that comes.
    let t0 = Instant::now();
    let mut d = Debounce::new(t0);
    assert_eq!(d.see(t0 + Duration::from_millis(300), Some(AgentState::Blocked)), None);
    assert!(d.pending());
    assert_eq!(d.see(t0 + Duration::from_secs(5), Some(AgentState::Blocked)), Some(AgentState::Blocked));
    assert!(!d.pending());
}

/// A recording for the replay agent (`fixtures/agents/*.cast`): its size,
/// and its events (seconds, kind, text).
fn cast(name: &str) -> (u16, u16, Vec<(f64, String, String)>) {
    let path = format!("{}/fixtures/agents/{name}.cast", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut lines = text.lines();
    let header: serde_json::Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    let events = lines.filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect();
    (header["width"].as_u64().unwrap() as u16, header["height"].as_u64().unwrap() as u16, events)
}

/// A recording's resize ("r"), `COLSxROWS`.
fn resize(e: &mut GhosttyEngine, size: &str) {
    let (cols, rows) = size.split_once('x').unwrap();
    e.resize(cols.parse().unwrap(), rows.parse().unwrap());
}

/// Plays a recording through a terminal and reads the screen at each of
/// its markers, which say what the screen showed when it was recorded.
fn markers(agent_id: &str, name: &str) -> Vec<(f64, AgentState, Option<AgentState>)> {
    let (cols, rows, events) = cast(name);
    let mut e = GhosttyEngine::new(cols, rows);
    let mut out = vec![];
    for (t, kind, text) in events {
        match kind.as_str() {
            "o" => e.feed(text.as_bytes()),
            "r" => resize(&mut e, &text),
            "m" => {
                let want = match text.as_str() {
                    "working" => AgentState::Working,
                    "blocked" => AgentState::Blocked,
                    "idle" => AgentState::Idle,
                    other => panic!("{name}: marker {other}"),
                };
                let got = agent(agent_id).unwrap().detect(&e.title(), &e.screen_lines()).map(|d| d.state);
                out.push((t, want, got));
            }
            _ => {}
        }
    }
    out
}

#[test]
fn a_recorded_claude_code_session() {
    // Real Claude Code 2.1.289 (`record.py claude_turn`): the trust
    // dialog, a prompt, an approval, the turn, the transcript view while
    // idle and while working.
    let seen = markers("claude", "claude_turn");
    assert!(seen.len() >= 12, "{seen:?}");
    for (t, want, got) in &seen {
        assert_eq!(Some(*want), *got, "at {t}s: {seen:?}");
    }
}

#[test]
fn a_recorded_claude_code_prompt_redrawn() {
    // Real Claude Code 2.1.352 (`record.py claude_prompt_redraw`): at a
    // permission prompt, its window resized three times, then answered.
    let seen = markers("claude", "claude_prompt_redraw");
    assert!(seen.len() >= 8, "{seen:?}");
    for (t, want, got) in &seen {
        assert_eq!(Some(*want), *got, "at {t}s: {seen:?}");
    }
}

#[test]
fn a_recorded_claude_code_asking_twice() {
    // Real Claude Code 2.1.352 (`record.py claude_two_prompts`): two
    // commands at once, so answering the first prompt puts the second up
    // 21 ms later, its spinner title between (Arugula #2407).
    let seen = markers("claude", "claude_two_prompts");
    assert!(seen.len() >= 6, "{seen:?}");
    for (t, want, got) in &seen {
        assert_eq!(Some(*want), *got, "at {t}s: {seen:?}");
    }
}

#[test]
fn a_dialog_looked_at_mid_redraw_is_still_blocked() {
    use AgentState::*;
    // Arugula #2406: the first resize in `claude_prompt_redraw`, cut where
    // Claude Code has erased its screen and not yet drawn it again, as a
    // look between two reads would see it.
    let (cols, rows, events) = cast("claude_prompt_redraw");
    let first = events.iter().position(|(_, kind, _)| kind == "r").unwrap();
    let mut e = GhosttyEngine::new(cols, rows);
    for (_, kind, text) in &events[..first] {
        if kind == "o" {
            e.feed(text.as_bytes());
        }
    }
    assert_eq!(state("claude", &e).map(|s| (s.0, s.1)), Some((Blocked, "permission_prompt")));
    resize(&mut e, &events[first].2);
    let redraw = &events[first + 1].2;
    assert!(redraw.starts_with("\x1b[1D\x1b[6B\x1b[H\x1b[2K"), "{redraw:?}");
    // Its first 199 bytes erase every line.
    let (erased, rest) = redraw.split_at(199);
    e.feed(erased.as_bytes());
    let cut = agent("claude").unwrap().detect(&e.title(), &e.screen_lines());
    assert_eq!(cut.as_ref().map(|d| (d.state, d.rule)), Some((Idle, "title_idle")), "{:?}", e.screen_lines());
    // Had its title been a spinner then, the cut would read working.
    let spinner = agent("claude").unwrap().detect("◑ Touch made-by-claude.txt", &e.screen_lines());
    assert_eq!(spinner.map(|d| (d.state, d.rule)), Some((Working, "title_spinner")));
    e.feed(rest.as_bytes());
    assert_eq!(state("claude", &e).map(|s| (s.0, s.1)), Some((Blocked, "permission_prompt")));
    // Neither cut, looked at a moment before the whole frame, is reported.
    let t0 = Instant::now();
    let at = |ms| t0 + Duration::from_millis(ms);
    for cut in [Idle, Working] {
        let mut d = Debounce::new(t0);
        assert_eq!(d.see(at(2000), Some(Blocked)), Some(Blocked));
        assert_eq!(d.see(at(5000), Some(cut)), None);
        assert_eq!(d.see(at(5005), Some(Blocked)), None);
        assert_eq!(d.shown(), Some(Blocked));
    }
}

#[test]
fn a_recorded_codex_session() {
    let seen = markers("codex", "codex_turn");
    assert!(seen.len() >= 6, "{seen:?}");
    for (t, want, got) in &seen {
        assert_eq!(Some(*want), *got, "at {t}s: {seen:?}");
    }
}

#[test]
fn explain_says_which_rule_saw_what() {
    let e = draw("claude_permission");
    let looks = agent("claude").unwrap().explain(&e.title(), &e.screen_lines());
    // Highest priority first; the first that matched is the one detect
    // answers with.
    assert!(looks.windows(2).all(|w| w[0].priority >= w[1].priority));
    let fired = looks.iter().find(|l| l.matched).unwrap();
    assert_eq!((fired.rule, fired.state), ("permission_prompt", AgentState::Blocked));
    assert_eq!(fired.region, "after the last rule");
    assert!(fired.text.iter().any(|l| l.contains("Do you want to proceed?")), "{fired:?}");
    let title = looks.iter().find(|l| l.rule == "title_idle").unwrap();
    assert_eq!(title.text, vec!["✳ Create a file".to_owned()]);
}
