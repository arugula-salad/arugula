//! The cards a session here has raised on a person and that still wait,
//! for its character's talker on a call (Arugula #2331).
//!
//! When a session raises an approval card, a to-do or a board ask, its
//! tool says so here ([`raised`]), and when it's answered, withdrawn or
//! replaced, the answer's delivery or the tool says that too ([`answered`],
//! [`gone`]). Each call running here hears both ([`super::Down::Card`]),
//! and while the talker on it is that session's character, and the card's
//! person is on the call, the talker is told (`talker.card`): it says the
//! card at the next gap in the talk, again once after a quiet spell, and
//! what started once it's answered. A talker coming on is told the ones
//! already open (`talker.cards`), to answer "what are you waiting on?"
//! with, so it never reads out a backlog.
//!
//! The list is kept in the state dir ([`FILE`]), so a daemon that
//! restarts (every update) still knows them. As a talker comes on, the
//! ones its owner's cards and asks no longer hold (`AGENT_PERSON_ASKS`,
//! read with this machine's credential) are dropped first: answered while
//! the daemon was down ([`seed`]).

use std::{
    collections::HashSet,
    path::Path,
    sync::{Arc, LazyLock, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use arugula_control_wire::boards::{PersonAsks, agent_person_asks};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Down, RUNNING};
use crate::server::App;

/// One open card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    /// `prp_…` or `ask_…`.
    pub id: String,
    /// `approval`, `todo` or `ask` (a board ask).
    pub kind: String,
    /// The name of the session that raised it, here.
    pub session: String,
    /// Whom it waits on: their account; none for this machine's owner,
    /// whom an approval card or a to-do is always for.
    pub person: Option<String>,
    /// What it asks, in a few spoken words: "start an agent on #12".
    pub text: String,
    /// What starts once it's approved, as a sentence: "An agent's starting
    /// on #12." None: nothing to say but that it's approved.
    pub starts: Option<String>,
    /// When it was raised (ms).
    pub at: u64,
    /// Raised since this daemon started: never read from [`FILE`].
    #[serde(skip)]
    pub fresh: bool,
}

impl Card {
    /// A card raised now.
    pub fn new(
        id: &str,
        kind: &str,
        session: &str,
        person: Option<String>,
        text: &str,
        starts: Option<String>,
    ) -> Card {
        Card {
            id: id.into(),
            kind: kind.into(),
            session: session.into(),
            person,
            text: text.into(),
            starts,
            at: now_ms(),
            fresh: true,
        }
    }
}

/// What a call hears of a card.
#[derive(Debug)]
pub(super) enum News {
    /// Raised.
    Open(Card),
    /// Answered, with what to say of it (none: nothing).
    Answered(Card, Option<String>),
    /// Withdrawn, replaced or dismissed: dropped, unsaid.
    Gone(Card),
}

impl News {
    fn card(&self) -> &Card {
        match self {
            News::Open(c) | News::Answered(c, _) | News::Gone(c) => c,
        }
    }
}

/// The open cards, in the state dir.
pub const FILE: &str = "call-cards.json";

/// At most this many open cards are kept: the oldest go first.
const KEPT: usize = 50;

/// A card older than this is let go: its session has long moved on.
const KEPT_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// A card raised this recently, when its talker comes on, is said as new:
/// it was raised as the talker joined.
const NEW_MS: u64 = 30_000;

/// The open cards, once read from [`FILE`].
static OPEN: LazyLock<Mutex<Option<Vec<Card>>>> = LazyLock::new(|| Mutex::new(None));

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The open cards, read from `dir` the first time, then changed by `f`
/// and written back when it says so.
fn with<T>(dir: &Path, f: impl FnOnce(&mut Vec<Card>) -> (T, bool)) -> T {
    let mut open = OPEN.lock().unwrap();
    let cards = open.get_or_insert_with(|| read(dir));
    let (out, changed) = f(cards);
    if changed && let Ok(b) = serde_json::to_vec(cards) {
        let tmp = dir.join(format!("{FILE}.tmp"));
        if std::fs::write(&tmp, b).and_then(|()| std::fs::rename(&tmp, dir.join(FILE))).is_err() {
            tracing::warn!("couldn't keep the open cards for calls in {FILE}");
        }
    }
    out
}

/// The open cards kept in `dir`, but those past [`KEPT_MS`]: none fresh.
fn read(dir: &Path) -> Vec<Card> {
    let now = now_ms();
    let mut read: Vec<Card> =
        std::fs::read(dir.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    read.retain(|c| now.saturating_sub(c.at) < KEPT_MS);
    read
}

/// Card `card` was raised by a session on this machine (state dir `dir`):
/// the calls here hear it.
pub fn raised(dir: &Path, card: Card) {
    with(dir, |open| {
        open.retain(|c| c.id != card.id);
        open.push(card.clone());
        let over = open.len().saturating_sub(KEPT);
        open.drain(..over);
        ((), true)
    });
    tell(News::Open(card));
}

/// Card `id` was answered, as `told` says to its session (the answer's
/// mention): the calls here hear what to say of it. Told again, or one not
/// raised here, does nothing.
pub fn answered(dir: &Path, id: &str, told: &str) {
    if let Some(card) = take(dir, id) {
        let said = answer_line(&card, told);
        tell(News::Answered(card, said));
    }
}

/// Card `id` was withdrawn or replaced by its session: dropped, unsaid.
pub fn gone(dir: &Path, id: &str) {
    if let Some(card) = take(dir, id) {
        tell(News::Gone(card));
    }
}

fn take(dir: &Path, id: &str) -> Option<Card> {
    with(dir, |open| match open.iter().position(|c| c.id == id) {
        Some(at) => (Some(open.remove(at)), true),
        None => (None, false),
    })
}

fn tell(news: News) {
    let news = Arc::new(news);
    for (_, worker) in RUNNING.lock().unwrap().values() {
        let _ = worker.send(Down::Card(news.clone()));
    }
}

/// The ids of the cards and board asks still open for this machine's
/// owner, as control has them; none when it can't say.
async fn still_open(app: &App) -> Option<HashSet<String>> {
    let v = match app.control.cloud(reqwest::Method::GET, &agent_person_asks(None), None).await {
        Ok(v) => v,
        Err(e) => {
            tracing::info!("call cards: control's open asks: {e}");
            return None;
        }
    };
    let asks: PersonAsks = serde_json::from_value(v).ok()?;
    Some(asks.cards.into_iter().map(|c| c.id).chain(asks.asks.into_iter().map(|a| a.ask.id)).collect())
}

/// Whether `card` still waits, by what control says is open for `owner`
/// (`still`; none: it couldn't say). One for the owner is checked there;
/// one for someone else, or with no answer from control, only if it was
/// raised since this daemon started, so it was heard of if it was answered.
fn holds(card: &Card, still: Option<&HashSet<String>>, owner: &str) -> bool {
    let owners = card.person.as_deref().is_none_or(|p| p == owner);
    match still {
        Some(still) if owners => still.contains(&card.id),
        _ => card.fresh,
    }
}

/// The worker's `talker.cards` for a talker that just came on as
/// `session`'s character: the cards still open for the people on the call
/// ([`holds`]; the owner's that control no longer lists are dropped here
/// too), each marked `new` when it was raised as the talker joined. None:
/// there are none.
pub(super) async fn seed(app: &App, session: &str, people: &[Value], owner: &str) -> Option<Value> {
    let still = still_open(app).await;
    let dir = app.control.state_dir().to_owned();
    let now = now_ms();
    let cards: Vec<Value> = with(&dir, |open| {
        let n = open.len();
        if let Some(still) = &still {
            open.retain(|c| c.person.as_deref().is_some_and(|p| p != owner) || still.contains(&c.id));
        }
        let cards = open
            .iter()
            .filter(|c| holds(c, still.as_ref(), owner))
            .filter_map(|c| {
                for_whom(c, session, people, owner).map(|w| card_json(c, w, now.saturating_sub(c.at) < NEW_MS))
            })
            .collect();
        (cards, open.len() != n)
    });
    (!cards.is_empty()).then(|| json!({ "type": "talker.cards", "cards": cards }))
}

/// Whom `card` is for on the call, if its session is the talker's
/// (`session`) and its person is on it (`people`, as the worker last said):
/// "" for `owner`, else their name as they joined.
fn for_whom(card: &Card, session: &str, people: &[Value], owner: &str) -> Option<String> {
    if card.session.trim() != session.trim() {
        return None;
    }
    let person = card.person.as_deref().unwrap_or(owner);
    let p = people.iter().find(|p| p["kind"] == "account" && p["id"].as_str() == Some(person))?;
    Some(if person == owner { String::new() } else { p["name"].as_str().unwrap_or_default().to_owned() })
}

fn card_json(card: &Card, whom: String, new: bool) -> Value {
    json!({ "id": card.id, "kind": card.kind, "text": card.text, "for": whom, "new": new })
}

/// The worker's `talker.card` for `news`, when the talker on the call is
/// `session`'s character and the card's person is on it.
pub(super) fn told(news: &News, session: &str, people: &[Value], owner: &str) -> Option<Value> {
    let card = news.card();
    if card.session.trim() != session.trim() {
        return None;
    }
    let whom = for_whom(card, session, people, owner);
    let mut msg = match news {
        News::Open(c) => card_json(c, whom?, true),
        // Its person may have left since: it's dropped all the same.
        News::Answered(c, said) => json!({ "id": c.id, "state": "answered", "said": whom.and(said.clone()) }),
        News::Gone(c) => json!({ "id": c.id, "state": "gone" }),
    };
    msg["type"] = json!("talker.card");
    if matches!(news, News::Open(_)) {
        msg["state"] = json!("open");
    }
    Some(msg)
}

/// What the call hears once `card` is answered, from what its session is
/// told (control's words, as `answers.rs` there writes them); none for a
/// dismissal or a withdrawal, which start nothing.
fn answer_line(card: &Card, told: &str) -> Option<String> {
    let told = told.lines().find(|l| !l.trim().is_empty()).unwrap_or_default();
    if told.contains(", and it failed: ") {
        return Some("You approved it, but it didn't go through. The card says why.".into());
    }
    if told.contains(" approved your card ") {
        return Some(match &card.starts {
            Some(s) => format!("Approved. {s}"),
            None => "Approved.".into(),
        });
    }
    if told.contains(" denied your card ") {
        return Some("Denied, so nothing started.".into());
    }
    if told.contains("Your to-do ") && told.contains(" is done: ") {
        return Some("Thanks, that to-do's done.".into());
    }
    if told.contains(" can't do your to-do ") {
        return Some("Noted: that to-do can't be done.".into());
    }
    if told.contains(" answered your ask ") {
        return Some("Got your answer.".into());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str, person: Option<&str>) -> Card {
        Card::new(
            id,
            "approval",
            "chief-of-staff",
            person.map(str::to_owned),
            "start an agent on #2330",
            Some("An agent's starting on #2330.".into()),
        )
    }

    fn people() -> Vec<Value> {
        vec![
            json!({ "kind": "account", "id": "acc_jake", "name": "Jake" }),
            json!({ "kind": "account", "id": "acc_aaron", "name": "Aaron" }),
            json!({ "kind": "character", "id": "chr_cos", "name": "Chief" }),
        ]
    }

    /// The state dir every test here shares, as the daemon has one.
    fn dir() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("arugula-call-cards-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn kept(id: &str) -> bool {
        with(&dir(), |open| (open.iter().any(|c| c.id == id), false))
    }

    #[test]
    fn a_card_is_told_only_to_its_sessions_talker_with_its_person_on() {
        let c = card("prp_1", None);
        let msg = told(&News::Open(c.clone()), "chief-of-staff", &people(), "acc_jake").unwrap();
        assert_eq!(msg["type"], "talker.card");
        assert_eq!(msg["state"], "open");
        assert_eq!(msg["for"], "", "the owner's own card is theirs: no name");
        assert_eq!(msg["text"], "start an agent on #2330");
        assert!(told(&News::Open(c.clone()), "designer", &people(), "acc_jake").is_none(), "another character's");
        let gone = [json!({ "kind": "account", "id": "acc_aaron", "name": "Aaron" })];
        assert!(told(&News::Open(c), "chief-of-staff", &gone, "acc_jake").is_none(), "its person isn't on");
        let theirs = told(&News::Open(card("ask_2", Some("acc_aaron"))), "chief-of-staff", &people(), "acc_jake");
        assert_eq!(theirs.unwrap()["for"], "Aaron", "someone else's is said with their name");
    }

    #[test]
    fn an_answer_says_what_started_and_a_withdrawal_nothing() {
        let c = card("prp_1", None);
        let approved = "Jake approved your card prp_1 (start on #2330 \"x\"): started agent block %5 on #2330.";
        assert_eq!(answer_line(&c, approved).as_deref(), Some("Approved. An agent's starting on #2330."));
        let msg = told(&News::Answered(c.clone(), answer_line(&c, approved)), "chief-of-staff", &people(), "acc_jake");
        assert_eq!(msg.as_ref().unwrap()["state"], "answered");
        assert_eq!(msg.unwrap()["said"], "Approved. An agent's starting on #2330.");
        let failed = "Jake approved your card prp_1 (start), and it failed: no clone.";
        assert!(answer_line(&c, failed).unwrap().contains("didn't go through"));
        assert_eq!(
            answer_line(&c, "Jake denied your card prp_1 (start).").as_deref(),
            Some("Denied, so nothing started.")
        );
        assert_eq!(answer_line(&c, "Jake dismissed your card prp_1 (start): dismissed by Jake."), None);
        let gone = told(&News::Gone(c), "chief-of-staff", &people(), "acc_jake").unwrap();
        assert_eq!(gone["state"], "gone");
    }

    #[test]
    fn every_call_here_hears_a_card() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        RUNNING.lock().unwrap().insert("room_cards_heard".into(), ("cwk_cards".into(), tx));
        raised(&dir(), card("prp_heard", None));
        gone(&dir(), "prp_heard");
        RUNNING.lock().unwrap().remove("room_cards_heard");
        let mut heard = vec![];
        while let Ok(Down::Card(n)) = rx.try_recv() {
            match &*n {
                News::Open(c) if c.id == "prp_heard" => heard.push("open"),
                News::Gone(c) if c.id == "prp_heard" => heard.push("gone"),
                _ => {}
            }
        }
        assert_eq!(heard, ["open", "gone"]);
    }

    #[test]
    fn answered_elsewhere_drops_it_once() {
        raised(&dir(), card("prp_answered_elsewhere", None));
        assert!(kept("prp_answered_elsewhere"));
        answered(&dir(), "prp_answered_elsewhere", "Jake approved your card prp_answered_elsewhere (start): ok.");
        assert!(!kept("prp_answered_elsewhere"));
        // Told again (control sends an answer more than once): nothing.
        answered(&dir(), "prp_answered_elsewhere", "again");
        gone(&dir(), "prp_answered_elsewhere");
    }

    #[test]
    fn a_restart_keeps_the_open_cards_and_control_says_which_still_hold() {
        // What the daemon wrote before it restarted: one card a week and
        // more old, let go; the rest read back, none of them fresh.
        let d = std::env::temp_dir().join(format!("arugula-call-cards-restart-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut old = card("prp_old", None);
        old.at = now_ms() - KEPT_MS - 1;
        let kept = [card("prp_open", None), card("prp_answered", None), card("ask_aaron", Some("acc_aaron")), old];
        std::fs::write(d.join(FILE), serde_json::to_vec(&kept).unwrap()).unwrap();
        let read = read(&d);
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(read.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["prp_open", "prp_answered", "ask_aaron"]);
        assert!(read.iter().all(|c| !c.fresh));
        // Control lists the owner's that are still open: the one answered
        // while the daemon was down isn't. Someone else's it can't check.
        let still: HashSet<String> = ["prp_open".to_owned()].into();
        let holding: Vec<&str> =
            read.iter().filter(|c| holds(c, Some(&still), "acc_jake")).map(|c| c.id.as_str()).collect();
        assert_eq!(holding, ["prp_open"]);
        // With no word from control, only what was raised since it started.
        assert!(read.iter().all(|c| !holds(c, None, "acc_jake")));
        assert!(holds(&card("prp_new", None), None, "acc_jake"));
        assert!(holds(&card("ask_new", Some("acc_aaron")), Some(&still), "acc_jake"), "heard of if answered");
    }
}
