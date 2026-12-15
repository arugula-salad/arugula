//! The talker's guided session (Arugula #2242): watched while it's on,
//! told only what changed, and moved with the heard line's key and time.

use std::sync::Mutex;

use arugula_control_wire::guided::{EntryKind, GuidedEntry, GuidedOp, StepState, parse_steps};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};

use super::*;
use crate::call_pack::tests::{Fake, ROOM};

const KIT: &str = "| # | Do | You should see | Snag if |\n|---|---|---|---|\n\
    | a1 | Download from arugula.io | The dmg | A sign-up wall |\n\
    | a2 | Install and open the app | One macOS question | A hang |\n\
    | a3 | Look at the first window | Your work | A shell |\n";

fn session(rev: u64, current: &str, log: &[u64]) -> Value {
    let s = GuidedSession {
        id: "gds_1".into(),
        room: ROOM.into(),
        title: "macOS rehearsal".into(),
        steps: parse_steps(KIT),
        current: Some(current.into()),
        started_at: 1_000,
        rev,
        log: log
            .iter()
            .map(|&seq| GuidedEntry { seq, at: 1_000 + seq, kind: EntryKind::Moved, ..Default::default() })
            .collect(),
        ..Default::default()
    };
    serde_json::to_value(s).unwrap()
}

fn one() -> String {
    agent_room_guided_one(ROOM, "gds_1")
}

/// The room's running guided session goes to the talker once, without
/// its log; then its changes are read after the last entry seen, and only
/// a new `rev` is told.
#[tokio::test]
async fn a_running_session_is_told_once_and_its_changes_after() {
    let f = Fake::new()
        .on(&agent_room_guided(ROOM), session(3, "a1", &[1, 2, 3]))
        .on(&one(), session(3, "a1", &[]))
        .on(&one(), session(4, "a2", &[4]));
    let g = Guided::default();
    let told = g.watch_with(&f, ROOM).await.expect("told");
    assert_eq!(told["type"], GUIDED);
    assert_eq!(told["session"]["current"], "a1");
    assert_eq!(told["session"]["steps"][2]["see"], "Your work");
    assert_eq!(told["session"]["log"], json!([]), "never its log");
    assert!(g.watch_with(&f, ROOM).await.is_none(), "nothing new");
    let moved = g.watch_with(&f, ROOM).await.expect("moved on the page");
    assert_eq!(moved["session"]["current"], "a2");
    let base = one();
    assert_eq!(f.asked(), [agent_room_guided(ROOM), format!("{base}?after=3"), format!("{base}?after=3")]);
}

/// With none running, the room is looked at no more often than
/// [`LOOK_EVERY`]; and one that ended is told, so the talker stops
/// carrying it, and the room is looked at again for the next.
#[tokio::test]
async fn an_ended_session_is_told_and_the_room_looked_at_again() {
    let mut ended = session(9, "a3", &[1]);
    ended["ended_at"] = json!(5_000);
    let f = Fake::new().on(&agent_room_guided(ROOM), session(3, "a1", &[1])).on(&one(), ended);
    let g = Guided::default();
    assert!(g.watch_with(&f, ROOM).await.is_some());
    let told = g.watch_with(&f, ROOM).await.expect("ended");
    assert_eq!(told["session"]["ended_at"], 5_000);
    // Not running: the room's, but not within LOOK_EVERY of the last look.
    assert!(g.watch_with(&f, ROOM).await.is_none());
    assert_eq!(f.asked().len(), 2);
}

/// A room with no guided session (control's 404), or control away: the
/// talker is told nothing.
#[tokio::test]
async fn no_session_tells_nothing() {
    let g = Guided::default();
    assert!(g.watch_with(&Fake::new(), ROOM).await.is_none());
}

/// Control, as the talker moves: what was posted, answered as control
/// answers a move.
#[derive(Default)]
struct Moves {
    posted: Mutex<Vec<(String, Value)>>,
    fail: bool,
}

impl Posts for Moves {
    fn post<'a>(&'a self, path: &'a str, body: Value) -> BoxFuture<'a, Result<Value, String>> {
        Box::pin(async move {
            if self.fail {
                return Err("control says 409: it ended".into());
            }
            self.posted.lock().unwrap().push((path.to_owned(), body));
            let entry = GuidedEntry {
                seq: 4,
                at: 2_000,
                step: Some("a1".into()),
                kind: EntryKind::Snagged,
                ..Default::default()
            };
            Ok(json!({ "session": session(4, "a1", &[]), "entries": [entry] }))
        })
    }
}

fn ask(v: Value) -> MoveAsk {
    serde_json::from_value(v).unwrap()
}

/// A snag said on the call is posted as it is, with the heard line's key
/// and time, and answered with the session as it is now.
#[tokio::test]
async fn a_move_is_posted_with_its_key_and_time() {
    let p = Moves::default();
    let g = Guided::default();
    let done = g
        .moved_with(
            &p,
            ROOM,
            ask(json!({ "type": GUIDED, "id": "g1", "guided": "gds_1",
                        "move": { "op": "mark", "state": "snagged", "text": "a modal first", "key": "acct_jake:1999", "at": 1_999,
                                  "speaker": { "kind": "account", "id": "acct_jake", "name": "Jake" } } })),
        )
        .await;
    assert_eq!(done["type"], GUIDED_DONE);
    assert_eq!(done["id"], "g1");
    assert_eq!(done["ok"], true);
    assert_eq!(done["moved"], true);
    assert_eq!(done["session"]["rev"], 4);
    let posted = p.posted.lock().unwrap().clone();
    assert_eq!(posted[0].0, agent_room_guided_moves(ROOM, "gds_1"));
    let mv: GuidedMove = serde_json::from_value(posted[0].1.clone()).unwrap();
    assert_eq!(
        mv.op,
        GuidedOp::Mark { step: None, state: StepState::Snagged, text: Some("a modal first".into()), next: false }
    );
    assert_eq!((mv.key.as_deref(), mv.at), (Some("acct_jake:1999"), Some(1_999)));
    // Who said it goes up with it (Arugula #2258).
    assert_eq!(mv.speaker.map(|s| (s.kind, s.id, s.name)), Some(("account".into(), "acct_jake".into(), "Jake".into())));
    // The move told the talker this rev: the watch doesn't again.
    let f = Fake::new().on(&one(), session(4, "a1", &[4]));
    assert!(g.watch_with(&f, ROOM).await.is_none());
    assert_eq!(f.asked(), [format!("{}?after=0", one())]);
}

/// A move control refused says why, and nothing else.
#[tokio::test]
async fn a_refused_move_says_why() {
    let p = Moves { fail: true, ..Default::default() };
    let done = Guided::default()
        .moved_with(&p, ROOM, ask(json!({ "id": "g2", "guided": "gds_1", "move": { "op": "next", "from": "a1" } })))
        .await;
    assert_eq!(done, json!({ "type": GUIDED_DONE, "id": "g2", "ok": false, "error": "control says 409: it ended" }));
}
