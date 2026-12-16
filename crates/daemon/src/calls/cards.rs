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
//! The list is this daemon's, in memory: a card raised before it last
//! started isn't in it.

use std::{
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use super::{Down, RUNNING};

/// One open card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// `prp_…` or `ask_…`.
    pub id: String,
    /// `approval`, `todo` or `ask` (a board ask).
    pub kind: &'static str,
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
    /// When it was raised.
    pub at: Instant,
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

/// At most this many open cards are kept: the oldest go first.
const KEPT: usize = 50;

/// A card raised this recently, when its talker comes on, is said as new:
/// it was raised as the talker joined.
const NEW_FOR: Duration = Duration::from_secs(30);

static OPEN: LazyLock<Mutex<Vec<Card>>> = LazyLock::new(|| Mutex::new(Vec::new()));

/// Card `card` was raised: the calls here hear it.
pub fn raised(card: Card) {
    {
        let mut open = OPEN.lock().unwrap();
        open.retain(|c| c.id != card.id);
        open.push(card.clone());
        let over = open.len().saturating_sub(KEPT);
        open.drain(..over);
    }
    tell(News::Open(card));
}

/// Card `id` was answered, as `told` says to its session (the answer's
/// mention): the calls here hear what to say of it. Told again, or one not
/// raised here, does nothing.
pub fn answered(id: &str, told: &str) {
    if let Some(card) = take(id) {
        let said = answer_line(&card, told);
        tell(News::Answered(card, said));
    }
}

/// Card `id` was withdrawn or replaced by its session: dropped, unsaid.
pub fn gone(id: &str) {
    if let Some(card) = take(id) {
        tell(News::Gone(card));
    }
}

fn take(id: &str) -> Option<Card> {
    let mut open = OPEN.lock().unwrap();
    let at = open.iter().position(|c| c.id == id)?;
    Some(open.remove(at))
}

fn tell(news: News) {
    let news = Arc::new(news);
    for (_, worker) in RUNNING.lock().unwrap().values() {
        let _ = worker.send(Down::Card(news.clone()));
    }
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

/// The worker's `talker.cards` for a talker that just came on as
/// `session`'s character: the cards open for the people on the call, each
/// marked `new` when it was raised as the talker joined. None: there are
/// none.
pub(super) fn open_for(session: &str, people: &[Value], owner: &str) -> Option<Value> {
    let open = OPEN.lock().unwrap();
    let cards: Vec<Value> = open
        .iter()
        .filter_map(|c| for_whom(c, session, people, owner).map(|w| card_json(c, w, c.at.elapsed() < NEW_FOR)))
        .collect();
    (!cards.is_empty()).then(|| json!({ "type": "talker.cards", "cards": cards }))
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
        Card {
            id: id.into(),
            kind: "approval",
            session: "chief-of-staff".into(),
            person: person.map(str::to_owned),
            text: "start an agent on #2330".into(),
            starts: Some("An agent's starting on #2330.".into()),
            at: Instant::now(),
        }
    }

    fn people() -> Vec<Value> {
        vec![
            json!({ "kind": "account", "id": "acc_jake", "name": "Jake" }),
            json!({ "kind": "account", "id": "acc_aaron", "name": "Aaron" }),
            json!({ "kind": "character", "id": "chr_cos", "name": "Chief" }),
        ]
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
        raised(card("prp_heard", None));
        gone("prp_heard");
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
        let c = card("prp_answered_elsewhere", None);
        raised(c.clone());
        assert!(
            open_for("chief-of-staff", &people(), "acc_jake").unwrap()["cards"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["id"] == "prp_answered_elsewhere" && v["new"] == true)
        );
        answered("prp_answered_elsewhere", "Jake approved your card prp_answered_elsewhere (start): ok.");
        let left = open_for("chief-of-staff", &people(), "acc_jake");
        assert!(
            left.is_none_or(|v| v["cards"].as_array().unwrap().iter().all(|v| v["id"] != "prp_answered_elsewhere"))
        );
        // Told again (control sends an answer more than once): nothing.
        answered("prp_answered_elsewhere", "again");
        gone("prp_answered_elsewhere");
    }
}
