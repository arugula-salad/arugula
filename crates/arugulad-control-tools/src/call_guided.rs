//! A call's talker's guided session (Arugula #2242, the Guided sessions
//! Doc's ticket 3): the script it carries on the call, read and moved as
//! the talker with the call's credential, which control lets read the
//! room's guided sessions and move the one on its own call's room
//! ([`arugula_control_wire::guided`]).
//!
//! - **Watched:** while the talker is on, [`Guided::watch`] reads the
//!   running guided session's changes every [`WATCH_EVERY`] (its log after
//!   the last entry seen, so a long log is read once), or the room's last
//!   one every [`LOOK_EVERY`] while none runs, so one started mid-call is
//!   found. Each new `rev` goes down to the talker as [`GUIDED`]: the
//!   session without its log. A move made on the page reaches the talker
//!   within a watch.
//! - **Moved:** the talker's step words ("next", "passed", "snag …") and
//!   notes go up as [`GUIDED`] `{id, guided, move}`, posted as they are
//!   ([`Guided::moved`]), each with the heard line's `key` and `at`, and
//!   come back as [`GUIDED_DONE`] with the session as it is now.
//!
//! Neither goes through the talker's hand-offs ([`crate::call_acts`]): a
//! step word is never a request to the character's session.

use std::time::Duration;

use arugula_control_wire::guided::{
    GuidedMove, GuidedMoved, GuidedSession, agent_room_guided, agent_room_guided_moves, agent_room_guided_one,
};
use arugulad_base::acting::as_character;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{sync::Mutex, time::Instant};

use crate::{
    call_acts::Posts,
    call_pack::{Control, PackAsk, Reads, get},
    server::App,
};

/// The talker's word for its guided session: down, the session as it is
/// now; up, a move.
pub const GUIDED: &str = "talker.guided";

/// A move's answer, down.
pub const GUIDED_DONE: &str = "talker.guided.done";

/// How often a running guided session's changes are read.
pub const WATCH_EVERY: Duration = Duration::from_secs(3);

/// How often the room is looked at for one while none runs.
pub const LOOK_EVERY: Duration = Duration::from_secs(10);

/// A move, as the talker asks it.
#[derive(Debug, Deserialize)]
pub struct MoveAsk {
    pub id: String,
    /// The guided session, `gds_…`.
    pub guided: String,
    #[serde(rename = "move")]
    pub mv: GuidedMove,
}

/// What the talker was last told, and where the watch reads from.
#[derive(Debug, Default)]
struct Seen {
    /// The guided session last read, and whether it was running.
    id: Option<String>,
    running: bool,
    /// Its `rev` the talker has.
    rev: u64,
    /// Its log's last entry read.
    seq: u64,
    /// When the room was last looked at for one.
    looked: Option<Instant>,
}

/// One talker's guided session.
#[derive(Default)]
pub struct Guided {
    seen: Mutex<Seen>,
}

impl Guided {
    /// [`Guided::watch_with`], read as the talker.
    pub async fn watch(&self, app: &App, pack: &PackAsk) -> Option<Value> {
        Box::pin(as_character(Some(pack.acting()), self.watch_with(&Control(app), &pack.room))).await
    }

    /// The room's guided session for the talker ([`GUIDED`]), read through
    /// `r`, when it changed since it was last told; None when it didn't,
    /// the room has none, or control didn't answer (the next watch reads
    /// again).
    pub async fn watch_with(&self, r: &dyn Reads, room: &str) -> Option<Value> {
        let mut seen = self.seen.lock().await;
        let path = match (&seen.id, seen.running) {
            (Some(id), true) => format!("{}?after={}", agent_room_guided_one(room, id), seen.seq),
            _ => {
                if seen.looked.is_some_and(|t| t.elapsed() < LOOK_EVERY) {
                    return None;
                }
                seen.looked = Some(Instant::now());
                agent_room_guided(room)
            }
        };
        let s: GuidedSession = get(r, &path).await.ok()?;
        told(&mut seen, s)
    }

    /// [`Guided::moved_with`], posted as the talker.
    pub async fn moved(&self, app: &App, pack: &PackAsk, ask: MoveAsk) -> Value {
        Box::pin(as_character(Some(pack.acting()), self.moved_with(&Posting(app), &pack.room, ask))).await
    }

    /// Make the talker's move `ask` through `p`: its [`GUIDED_DONE`], with
    /// the session as it is now, or why not.
    pub async fn moved_with(&self, p: &dyn Posts, room: &str, ask: MoveAsk) -> Value {
        let failed = |why: String| json!({ "type": GUIDED_DONE, "id": ask.id, "ok": false, "error": why });
        let body = match serde_json::to_value(&ask.mv) {
            Ok(b) => b,
            Err(e) => return failed(e.to_string()),
        };
        let m: GuidedMoved = match p.post(&agent_room_guided_moves(room, &ask.guided), body).await {
            Ok(v) => match serde_json::from_value(v) {
                Ok(m) => m,
                Err(e) => return failed(format!("Arugula cloud sent an answer I can't read: {e}")),
            },
            Err(e) => return failed(e),
        };
        // Its entries are read again by the next watch, with any that came
        // between: the talker needs none of them.
        let mut seen = self.seen.lock().await;
        let session = told(&mut seen, m.session.clone()).map(|t| t["session"].clone());
        json!({
            "type": GUIDED_DONE,
            "id": ask.id,
            "ok": true,
            "again": m.again,
            "moved": !m.entries.is_empty(),
            "session": session.unwrap_or_else(|| for_talker(m.session)),
        })
    }
}

/// `s`, just read, into `seen`: the talker's [`GUIDED`] when its `rev` (or
/// the session itself) is new to the talker.
fn told(seen: &mut Seen, mut s: GuidedSession) -> Option<Value> {
    let same = seen.id.as_deref() == Some(s.id.as_str());
    if !same {
        seen.seq = 0;
    }
    seen.seq = s.log.iter().map(|e| e.seq).fold(seen.seq, u64::max);
    seen.running = s.ended_at.is_none();
    if same && s.rev <= seen.rev {
        return None;
    }
    seen.id = Some(s.id.clone());
    seen.rev = s.rev;
    s.log.clear();
    Some(json!({ "type": GUIDED, "session": for_talker(s) }))
}

/// A guided session as the talker reads it: all but its log.
fn for_talker(mut s: GuidedSession) -> Value {
    s.log.clear();
    serde_json::to_value(s).unwrap_or_default()
}

struct Posting<'a>(&'a App);

impl Posts for Posting<'_> {
    fn post<'a>(&'a self, path: &'a str, body: Value) -> futures_util::future::BoxFuture<'a, Result<Value, String>> {
        Box::pin(async move {
            self.0.control.cloud_now(reqwest::Method::POST, path, Some(&body)).await.map_err(|e| e.to_string())
        })
    }
}

#[cfg(test)]
#[path = "call_guided_tests.rs"]
mod tests;
