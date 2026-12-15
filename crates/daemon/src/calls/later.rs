//! A call's summary, later (Arugula #2173): for a call that ended with
//! none, because this machine restarted or updated mid-call, or its worker
//! died, so no `ended` batch ever asked for one.
//!
//! [`catch_up`] asks control ([`agent_call_summaries`]) for a ticket for
//! each call this machine transcribed last that's over with no summary,
//! and summarises each, as the `ended` batch's answer would have been. It
//! runs a minute after the daemon starts ([`first`]), and when a worker here ends
//! without a summary. While such a call is still on (`waiting`), it asks
//! again every [`AGAIN`], for at most [`WAIT_MOST`].
//!
//! Control gives each call's ticket once, and moves the room's last
//! summarised call past it, so a summary is never posted twice. Here, each
//! call summarised (or too short to) is noted by its room and its first
//! and last transcript posts ([`DONE_FILE`]), so a ticket given again for
//! one never runs the model twice. [`by_hand`] is `calls.summarise`: one
//! room's call up to a post, run again whatever the note says.

use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use arugula_control_wire::chat::{CallSummaries, CallSummariesAsk, CallSummaryDue, agent_call_summaries};
use arugula_proto::calls::CallSummarised;

use super::summary::{self, Summarised};
use crate::{control::CloudRefused, server::App};

/// How long after the daemon starts it first asks: control has heard it's
/// back, and a call it left has had time to lose its worker.
/// `ARUGULA_CALL_SUMMARIES_AFTER_MS` sets it, for tests.
pub fn first() -> Duration {
    std::env::var("ARUGULA_CALL_SUMMARIES_AFTER_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map_or(Duration::from_secs(60), Duration::from_millis)
}
/// How often it asks while a call it transcribed is still on.
pub const AGAIN: Duration = Duration::from_secs(120);
/// How long it keeps asking for a call that's still on.
const WAIT_MOST: Duration = Duration::from_secs(3 * 60 * 60);
/// The calls summarised here, in the state dir's `calls/`: one line each,
/// `room from to`.
const DONE_FILE: &str = "summarised";
/// The most lines it keeps: the newest.
const DONE_KEPT: usize = 500;

/// Whether a catch-up runs, and whether it was asked for again since it
/// last asked control.
static ASKING: Mutex<Option<bool>> = Mutex::new(None);

/// Ask control, in `after`, for the calls this machine transcribed last
/// that ended with no summary, and summarise them. One runs at a time: one
/// asked for while another runs makes it ask again.
pub fn catch_up(app: &Arc<App>, after: Duration) {
    {
        let mut asking = ASKING.lock().unwrap();
        if let Some(again) = asking.as_mut() {
            *again = true;
            return;
        }
        *asking = Some(false);
    }
    let app = app.clone();
    crate::task::spawn(async move {
        tokio::time::sleep(after).await;
        let start = Instant::now();
        loop {
            let wait = match sweep(&app).await {
                Ok(waiting) => waiting,
                // Control from before #2173, or this machine isn't joined.
                Err(
                    CloudRefused::Said { status: 404 | 405, .. } | CloudRefused::NotJoined | CloudRefused::OldControl,
                ) => false,
                Err(e) => {
                    tracing::info!("calls' summaries: asking control: {}", super::said(&e));
                    true
                }
            };
            let again = {
                let mut asking = ASKING.lock().unwrap();
                let again = *asking == Some(true);
                if !again && !(wait && start.elapsed() < WAIT_MOST) {
                    *asking = None;
                    return;
                }
                *asking = Some(false);
                again
            };
            if !again {
                tokio::time::sleep(AGAIN).await;
            }
        }
    });
}

/// Ask control once and summarise what it gives: whether a call this
/// machine transcribed is still on.
async fn sweep(app: &App) -> Result<bool, CloudRefused> {
    let transcribing = super::RUNNING.lock().unwrap().keys().cloned().collect();
    let got = ask(app, CallSummariesAsk { transcribing, ..Default::default() }).await?;
    let dir = app.control.state_dir().join("calls");
    for due in got.calls {
        let key = Key::of(&due);
        if done(&dir).contains(&key) {
            tracing::info!("call in {}: posts {} to {} summarised here already", key.room, key.from, key.to);
            continue;
        }
        tracing::info!("call in {}: summarising posts {} to {}, which had no summary", key.room, key.from, key.to);
        run(app, &dir, due).await;
    }
    Ok(!got.waiting.is_empty())
}

/// `calls.summarise`: summarise `room`'s call up to post `to` (its last
/// without), as control gives its ticket.
pub async fn by_hand(app: &App, room: &str, to: Option<i64>) -> Result<CallSummarised, String> {
    let got = ask(app, CallSummariesAsk { room: Some(room.to_owned()), to, transcribing: vec![] })
        .await
        .map_err(|e| super::said(&e))?;
    let Some(due) = got.calls.into_iter().next() else {
        return Err(match got.waiting.is_empty() {
            true => format!("{room} has no transcript posts to summarise since its last summary"),
            false => format!("{room}'s call is still on: it's summarised when it ends"),
        });
    };
    let (from, to) = (due.ticket.from, due.ticket.to);
    let dir = app.control.state_dir().join("calls");
    match run(app, &dir, due).await {
        Summarised::Posted(seq) => Ok(CallSummarised { from, to, seq: Some(seq) }),
        Summarised::TooShort => Ok(CallSummarised { from, to, seq: None }),
        Summarised::Failed(why) => Err(why),
    }
}

async fn ask(app: &App, ask: CallSummariesAsk) -> Result<CallSummaries, CloudRefused> {
    let body = serde_json::to_value(&ask).unwrap_or_default();
    let v = app.control.cloud(reqwest::Method::POST, &agent_call_summaries(), Some(&body)).await?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

/// Summarise `due`, and note it done unless it failed (a failed one is
/// tried again when control gives its ticket again).
async fn run(app: &App, dir: &Path, due: CallSummaryDue) -> Summarised {
    let key = Key::of(&due);
    let said = summary::summarise(app, &due.room, due.ticket).await;
    if !matches!(said, Summarised::Failed(_)) {
        note_done(dir, &key);
    }
    said
}

/// A call, by its room and its first and last transcript posts.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Key {
    room: String,
    from: i64,
    to: i64,
}

impl Key {
    fn of(due: &CallSummaryDue) -> Self {
        Key { room: due.room.clone(), from: due.ticket.from, to: due.ticket.to }
    }

    fn line(&self) -> String {
        format!("{} {} {}", self.room, self.from, self.to)
    }

    fn parse(line: &str) -> Option<Self> {
        let mut w = line.split_whitespace();
        let (room, from, to) = (w.next()?, w.next()?.parse().ok()?, w.next()?.parse().ok()?);
        Some(Key { room: room.to_owned(), from, to })
    }
}

/// The calls noted summarised in `dir`.
fn done(dir: &Path) -> Vec<Key> {
    std::fs::read_to_string(dir.join(DONE_FILE)).unwrap_or_default().lines().filter_map(Key::parse).collect()
}

/// Note `key` summarised in `dir`, keeping the newest [`DONE_KEPT`].
fn note_done(dir: &Path, key: &Key) {
    let mut keys = done(dir);
    keys.retain(|k| k != key);
    keys.push(key.clone());
    let keep = keys.len().saturating_sub(DONE_KEPT);
    let text: String = keys[keep..].iter().map(|k| k.line() + "\n").collect();
    if let Err(e) = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(dir.join(DONE_FILE), text)) {
        tracing::warn!("calls' summaries: noting {}: {e}", key.line());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_is_noted_once_and_the_newest_are_kept() {
        let dir = crate::hosted::scratch("calls-noted");
        let key = |n: i64| Key { room: "dm_a".into(), from: n, to: n + 10 };
        assert!(done(dir.as_path()).is_empty());
        note_done(dir.as_path(), &key(1));
        note_done(dir.as_path(), &key(1));
        assert_eq!(done(dir.as_path()), vec![key(1)], "noted once");
        for n in 2..(DONE_KEPT as i64 + 5) {
            note_done(dir.as_path(), &key(n));
        }
        let kept = done(dir.as_path());
        assert_eq!(kept.len(), DONE_KEPT);
        assert!(!kept.contains(&key(1)), "the oldest go");
        assert_eq!(kept.last(), Some(&key(DONE_KEPT as i64 + 4)));
    }

    #[test]
    fn a_line_that_isnt_one_is_skipped() {
        let dir = crate::hosted::scratch("calls-noted-bad");
        std::fs::write(dir.as_path().join(DONE_FILE), "dm_a 1 9\nnonsense\ndm_b x 2\n").unwrap();
        assert_eq!(done(dir.as_path()), vec![Key { room: "dm_a".into(), from: 1, to: 9 }]);
    }
}
