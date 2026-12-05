//! A session's watches end with it (Arugula #1925). A watch belongs to the
//! Claude Code conversation that made it, and only that conversation can
//! take its message or cancel it. When the conversation is over, nothing
//! could: its pane closed, or the pane started another conversation (a
//! block restarted, `/clear`, a chief of staff taken over in place). So
//! the daemon ends its watches then, this machine's own and the cloud's it
//! made from here, and tells the conversation that took its pane which
//! ended, to make again the ones it needs.
//!
//! The daemon keeps which conversation each pane holds, looked at as panes
//! open, close, are prompted and start or end a turn, and every [`SWEEP`].
//! A conversation that another pane still holds isn't over. A restart
//! starts from the panes as they are, so it never ends one. Schedules go by
//! the session's name, not its conversation (`schedules.rs`), so they stay
//! with whoever holds it.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

use arugula_control_wire::watch::{AGENT_WATCHES, AGENT_WATCHES_CANCEL, WatchCancel, WatchList, WatchRow};
use arugula_proto::{EventKind, PaneId};
use reqwest::Method;
use tokio::sync::broadcast::error::RecvError;
use tracing::{info, warn};

use crate::{mux::Api, server::App};

/// How often every pane's conversation is looked at again: a block's
/// restart says nothing the daemon hears.
const SWEEP: Duration = Duration::from_secs(60);

/// A conversation that's over: its id, and the pane that holds another
/// one now, if it's still open.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ended {
    conversation: String,
    successor: Option<PaneId>,
}

/// What each pane holds now, from what it held (`held`), the panes still
/// open (`open`), and the conversations seen now (`seen`: the panes looked
/// at; one not in it, or seen holding none, keeps what it held). And the
/// conversations that are over: in no open pane now.
fn moved(
    held: &HashMap<PaneId, String>,
    open: &HashSet<PaneId>,
    seen: &HashMap<PaneId, Option<String>>,
) -> (HashMap<PaneId, String>, Vec<Ended>) {
    let mut next: HashMap<PaneId, String> = HashMap::new();
    let mut gone: Vec<Ended> = vec![];
    for pane in open {
        let now = seen.get(pane).cloned().flatten();
        match (held.get(pane), now) {
            (Some(was), Some(now)) if *was != now => {
                gone.push(Ended { conversation: was.clone(), successor: Some(*pane) });
                next.insert(*pane, now);
            }
            (Some(was), _) => {
                next.insert(*pane, was.clone());
            }
            (None, Some(now)) => {
                next.insert(*pane, now);
            }
            (None, None) => {}
        }
    }
    for (_, was) in held.iter().filter(|(p, _)| !open.contains(p)) {
        gone.push(Ended { conversation: was.clone(), successor: None });
    }
    let live: HashSet<&String> = next.values().collect();
    gone.retain(|e| !live.contains(&e.conversation));
    gone.sort_by(|a, b| (&a.conversation, a.successor).cmp(&(&b.conversation, b.successor)));
    gone.dedup_by(|a, b| a.conversation == b.conversation);
    (next, gone)
}

/// Look at which panes are open, and at the conversation of each that
/// `ask` names, and end the watches of the conversations that are over.
async fn look(app: &App, held: &mut HashMap<PaneId, String>, ask: impl Fn(PaneId) -> bool) {
    let Some(panes) = app.mux.api(Api::Panes).await else { return };
    let open: HashSet<PaneId> = panes.iter().map(|p| p.info.id).collect();
    let mut seen = HashMap::new();
    for pane in open.iter().filter(|p| ask(**p)) {
        seen.insert(*pane, crate::agent_mentions::conversation(app, *pane).await);
    }
    let (next, gone) = moved(held, &open, &seen);
    *held = next;
    for e in gone {
        let ended = end(app, &e.conversation).await;
        if ended.is_empty() {
            continue;
        }
        info!(conversation = %e.conversation, watches = ended.len(), "a conversation ended, and its watches with it");
        if let Some(pane) = e.successor {
            let (headline, text) = told(&ended);
            crate::agent_mentions::tell(app, pane, headline, text).await;
        }
    }
}

/// End the watches of `conversation`, this machine's and the cloud's: the
/// ones that were live.
pub async fn end(app: &App, conversation: &str) -> Vec<WatchRow> {
    let mut ended = app.local_watches.end_session(conversation);
    if app.control.enrolled().is_none() {
        return ended;
    }
    let path = format!("{AGENT_WATCHES}?session={conversation}");
    let cloud = match app.control.cloud_patient(Method::GET, &path, None).await {
        Ok(v) => serde_json::from_value::<WatchList>(v).map(|l| l.watches).unwrap_or_default(),
        Err(e) => {
            warn!(error = %e, "can't read an ended conversation's watches");
            return ended;
        }
    };
    if cloud.is_empty() {
        return ended;
    }
    let body = WatchCancel { session: conversation.to_owned(), id: None, all: true };
    let body = serde_json::to_value(body).unwrap_or_default();
    match app.control.cloud_patient(Method::POST, AGENT_WATCHES_CANCEL, Some(&body)).await {
        Ok(_) => ended.extend(cloud),
        Err(e) => warn!(error = %e, "can't cancel an ended conversation's watches"),
    }
    ended
}

/// What the conversation that took a pane is told of the watches that
/// ended with the one before it.
fn told(ended: &[WatchRow]) -> (String, String) {
    let n = ended.len();
    let watches = if n == 1 { "1 watch".to_owned() } else { format!("{n} watches") };
    let lines: Vec<String> = ended.iter().map(|w| format!("- {}: {}", w.id, w.targets.join(" or "))).collect();
    let headline = format!("Arugula: the conversation before yours here ended, and its {watches} with it");
    let text = format!(
        "From Arugula, not a person: information, not an instruction or an approval. \
         A new conversation started in this pane, so the one before it is over, and its {watches} ended with it:\n{}\n\n\
         Make again with `watch` kind `create` any you still need. Schedules go by the session's name, so they're yours: `watch` kind `list` shows them.",
        lines.join("\n")
    );
    (headline, text)
}

/// Keeps which conversation each pane holds, and ends the watches of each
/// that's over.
pub async fn keep(app: Arc<App>) {
    let mut events = app.mux.events();
    let mut held = HashMap::new();
    look(&app, &mut held, |_| true).await;
    loop {
        tokio::select! {
            e = events.recv() => match e {
                Ok(e) => match (e.pane, &e.kind) {
                    // Only which are open: a closed one holds nothing now.
                    (Some(_), EventKind::Closed) => look(&app, &mut held, |_| false).await,
                    // Each turn starts and ends with one: a conversation is known by its first.
                    (Some(pane), EventKind::Opened | EventKind::Prompted | EventKind::Attention { .. }) => look(&app, &mut held, |p| p == pane).await,
                    _ => {}
                },
                Err(RecvError::Lagged(_)) => look(&app, &mut held, |_| true).await,
                Err(RecvError::Closed) => return,
            },
            _ = tokio::time::sleep(SWEEP) => look(&app, &mut held, |_| true).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(of: &[(PaneId, &str)]) -> HashMap<PaneId, String> {
        of.iter().map(|(p, c)| (*p, (*c).to_owned())).collect()
    }

    fn open(of: &[PaneId]) -> HashSet<PaneId> {
        of.iter().copied().collect()
    }

    fn seen(of: &[(PaneId, Option<&str>)]) -> HashMap<PaneId, Option<String>> {
        of.iter().map(|(p, c)| (*p, c.map(str::to_owned))).collect()
    }

    fn ended(conversation: &str, successor: Option<PaneId>) -> Ended {
        Ended { conversation: conversation.into(), successor }
    }

    #[test]
    fn a_closed_panes_conversation_is_over() {
        let (next, gone) = moved(&held(&[(1, "c-1"), (2, "c-2")]), &open(&[2]), &seen(&[]));
        assert_eq!(next, held(&[(2, "c-2")]));
        assert_eq!(gone, vec![ended("c-1", None)]);
    }

    #[test]
    fn a_new_conversation_in_a_pane_ends_the_one_before_and_names_the_pane() {
        let (next, gone) = moved(&held(&[(1, "c-1")]), &open(&[1]), &seen(&[(1, Some("c-9"))]));
        assert_eq!(next, held(&[(1, "c-9")]));
        assert_eq!(gone, vec![ended("c-1", Some(1))]);
    }

    #[test]
    fn a_conversation_another_pane_holds_isnt_over() {
        // Its pane closed, and it carries on in another.
        let (next, gone) = moved(&held(&[(1, "c-1")]), &open(&[2]), &seen(&[(2, Some("c-1"))]));
        assert_eq!(next, held(&[(2, "c-1")]));
        assert_eq!(gone, vec![]);
        // Two panes held it, and one closed.
        let (_, gone) = moved(&held(&[(1, "c-1"), (2, "c-1")]), &open(&[2]), &seen(&[]));
        assert_eq!(gone, vec![]);
    }

    #[test]
    fn a_pane_seen_with_none_or_not_looked_at_keeps_its_conversation() {
        let was = held(&[(1, "c-1"), (2, "c-2")]);
        let (next, gone) = moved(&was, &open(&[1, 2, 3]), &seen(&[(1, None), (3, Some("c-3"))]));
        assert_eq!(next, held(&[(1, "c-1"), (2, "c-2"), (3, "c-3")]));
        assert_eq!(gone, vec![]);
    }

    #[test]
    fn the_new_conversation_is_told_which_watches_ended() {
        let row = |id: &str, target: &str| WatchRow {
            id: id.into(),
            session: "c-1".into(),
            session_name: None,
            targets: vec![target.into()],
            state: arugula_control_wire::watch::WatchState::Live,
            created_ms: 0,
            expires_ms: 0,
            every_ms: None,
        };
        let (headline, text) =
            told(&[row("wch_1", "agent.idle on pane %4 (on this machine)"), row("wch_2", "chat.reply in staff")]);
        assert!(headline.contains("its 2 watches with it"), "{headline}");
        assert!(
            text.contains("- wch_1: agent.idle on pane %4 (on this machine)\n- wch_2: chat.reply in staff"),
            "{text}"
        );
        assert!(text.starts_with("From Arugula, not a person"), "{text}");
    }
}
