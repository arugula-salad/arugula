//! A failed turn says so in the rooms it was answering (Arugula #1822).
//!
//! A session that answers a room (the chief of staff in its staff room, a
//! board's lead in its channel, an agent mentioned in a thread) takes each
//! post as a tagged follow-up ([`crate::agent_mentions`]). When the turn
//! that took it ends on an error (Claude Code's `StopFailure` hook in a
//! terminal, or an agent block's `session/prompt` answered with one: an
//! API, auth or credit error), the mux tells [`Followups::failed`], once
//! for a streak of failed turns. This posts one line in each room (in the
//! thread, for a reply) as the machine's agent, with the session's name,
//! its conversation and its pane, so the session isn't told its own line,
//! and a chip that opens the pane: "Chief of staff couldn't answer: Credit
//! balance is too low. Open its pane."
//!
//! [`Followups::failed`]: arugula_mux::mux::Followups::failed

use std::sync::Arc;

use arugula_control_wire::chat::agent_messages;
use arugula_proto::PaneId;
use serde_json::{Value, json};
use tracing::{info, warn};

use crate::{agent_mentions::MentionTag, server::App};

/// The longest error a line says, in characters.
const WHY_MAX: usize = 200;

/// A turn that took room mentions failed, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    pub pane: PaneId,
    pub tags: Vec<MentionTag>,
    pub why: String,
}

/// Posts a line for each failed turn the mux tells, as they come.
pub async fn keep_posting(app: Arc<App>, mut failed: tokio::sync::mpsc::UnboundedReceiver<Failed>) {
    while let Some(f) = failed.recv().await {
        post(&app, &f).await;
    }
}

async fn post(app: &App, f: &Failed) {
    let Some(machine) = app.control.enrolled().map(|e| e.keys.id()) else { return };
    let session = crate::agent_mentions::session_name(app, f.pane).await;
    let conversation = crate::agent_mentions::conversation(app, f.pane).await;
    let text = line(session.as_deref(), &f.why);
    for (room, parent) in rooms(&f.tags) {
        let body = body(&text, &machine, f.pane, session.as_deref(), conversation.as_deref(), parent);
        match app.control.cloud_patient(reqwest::Method::POST, &agent_messages(&room), Some(&body)).await {
            Ok(_) => info!(pane = f.pane, room, "said in the room that its turn failed"),
            Err(e) => warn!(pane = f.pane, room, error = %e, "can't say in the room that its turn failed"),
        }
    }
}

/// The rooms a failed turn answered, each once, with the thread to answer
/// in: a reply's root, or none for a top-level message. A watch's message
/// is no room's.
fn rooms(tags: &[MentionTag]) -> Vec<(String, Option<i64>)> {
    let mut out: Vec<(String, Option<i64>)> = vec![];
    for t in tags.iter().filter(|t| t.watch.is_none() && !t.room.is_empty()) {
        let parent = t.thread.as_ref().map(|th| th.root).filter(|&root| root != t.seq);
        if !out.iter().any(|(r, p)| *r == t.room && *p == parent) {
            out.push((t.room.clone(), parent));
        }
    }
    out
}

/// The line: who couldn't answer, and why, on one line.
fn line(session: Option<&str>, why: &str) -> String {
    let who = session.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("This agent");
    let one = why.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut why: String = one.chars().take(WHY_MAX).collect();
    if one.chars().count() > WHY_MAX {
        why = why.trim_end().to_owned() + "\u{2026}";
    }
    let why = why.trim_end_matches('.');
    format!("{who} couldn't answer: {why}. Open its pane.")
}

/// The post: as the session's own (its name, conversation and pane), so it
/// isn't told to the session, with a chip that opens the pane.
fn body(
    text: &str,
    machine: &str,
    pane: PaneId,
    session: Option<&str>,
    conversation: Option<&str>,
    parent: Option<i64>,
) -> Value {
    let mut body = json!({ "text": text, "pane": { "machine": machine, "pane": pane.to_string() }, "from_pane": pane });
    if let Some(s) = session {
        body["session"] = json!(s);
    }
    if let Some(c) = conversation {
        body["conversation"] = json!(c);
    }
    if let Some(p) = parent {
        body["parent"] = json!(p);
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_mentions::MentionThread;

    fn tag(room: &str, seq: i64, root: Option<i64>) -> MentionTag {
        MentionTag {
            room: room.into(),
            seq,
            headline: String::new(),
            thread: root.map(|root| MentionThread {
                root,
                head: String::new(),
                line: String::new(),
                tail: String::new(),
            }),
            watch: None,
        }
    }

    #[test]
    fn the_line_names_the_session_and_the_error_on_one_line() {
        assert_eq!(
            line(Some("Chief of staff"), "Credit balance is too low"),
            "Chief of staff couldn't answer: Credit balance is too low. Open its pane."
        );
        assert_eq!(
            line(None, "Overloaded.\n  Try again."),
            "This agent couldn't answer: Overloaded. Try again. Open its pane."
        );
        let long = line(Some(" "), &"x".repeat(500));
        assert!(long.starts_with("This agent couldn't answer: xxx") && long.contains("x\u{2026}. Open"), "{long}");
    }

    #[test]
    fn each_room_is_told_once_in_its_thread_and_a_watch_is_no_room() {
        let mut watch = tag("wch_1", 0, None);
        watch.watch = Some("wch_1".into());
        let tags = [
            tag("ch_staff", 4, Some(4)),
            tag("ch_staff", 5, None),
            tag("ch_b", 9, Some(2)),
            tag("ch_b", 10, Some(2)),
            watch,
        ];
        assert_eq!(rooms(&tags), [("ch_staff".to_owned(), None), ("ch_b".to_owned(), Some(2))]);
    }

    #[test]
    fn the_post_is_the_sessions_own_and_opens_its_pane() {
        let b = body("x", "m1", 7, Some("Chief of staff"), Some("conv"), Some(3));
        assert_eq!(
            b,
            json!({ "text": "x", "pane": { "machine": "m1", "pane": "7" }, "from_pane": 7,
                "session": "Chief of staff", "conversation": "conv", "parent": 3 })
        );
        assert_eq!(
            body("x", "m1", 7, None, None, None),
            json!({ "text": "x", "pane": { "machine": "m1", "pane": "7" }, "from_pane": 7 })
        );
    }
}
