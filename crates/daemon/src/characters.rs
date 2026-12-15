//! Which of this machine's sessions are characters (Arugula #1906,
//! aru-145): a session's name, and the character it is. What the chief of
//! staff was told apart by in three places (mentions held for it, its
//! Alone tier, its project) asks this instead.
//!
//! A session is a character by the first of these that knows it:
//!
//! - **A row** control gave for it ([`Characters::learn`]): its `chr_…`,
//!   template and zone, keyed by (character, zone) as aru-145's Model B
//!   has it. `start_agent {character}` (Arugula #1907) learns it from the
//!   row it asks control for.
//! - **A legacy name**, `Chief of staff · prj_…`
//!   ([`legacy_character`]): the chief of staff of that project. Cloud
//!   backfilled a row for each (#1903), so a chief of staff running from
//!   before keeps working with no restart.
//!
//! Its template (the registry, `arugula_proto::characters`) then says what
//! it may do, such as its Alone tier (`chief`).
//!
//! A board's lead in an agent block is a character **on calls only**
//! (Arugula #2140): control answers its taking the lead with its owner's
//! `lead` character, which [`keep_lead`] learns apart from the rows above
//! and keeps as the block's `config["call_character"]`. A call's `here()`
//! goes by it ([`on_calls`]); [`of_block`], which MCP's `dispatch` and the
//! Alone tier ask, never does, so the lead's own calls stay the machine's.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
};

use arugula_control_wire::{
    boards::LeadCharacter,
    sessions::{CHIEF_OF_STAFF, LEGACY_TEMPLATE, legacy_character},
};
use arugula_proto::{
    BlockType, PaneId,
    characters::{Template, lead_name, template},
};

use crate::{agent_mentions::slug, mux::Api, server::App};

/// A character's row, as control has it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct Row {
    /// `chr_…`.
    pub id: String,
    /// Its template's word.
    pub template: String,
    /// The zone this session serves: its projects' owner (`team:…` or
    /// `account:…`).
    pub zone: String,
    /// The project its home room is in.
    pub project: String,
}

/// A session that is a character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Character {
    /// Its session's name.
    pub session: String,
    pub template: &'static Template,
    /// The project its home room is in.
    pub project: String,
    /// Its `chr_…` and zone, when control gave its row; `None` for a legacy
    /// name, whose row only control has for now.
    pub row: Option<(String, String)>,
    /// What this one is called on a call, when it isn't its template's
    /// title: a board's lead's "<board> lead" (Arugula #2140).
    pub name: Option<String>,
    /// The board (`brd_…`) it leads, when it's a board's lead: its call
    /// pack reads it with the call's thread (Arugula #2141).
    pub board: Option<String>,
}

impl Character {
    /// The names its talker answers to on a call: its own (else its
    /// template's title), then its template's `spoken` ("Chief", "Lead").
    pub fn names(&self) -> [&str; 2] {
        [self.name.as_deref().unwrap_or(&self.template.title), &self.template.spoken]
    }
}

/// A character a session is on calls only (Arugula #2140), as a block
/// keeps it in `config["call_character"]`: a board's lead's `lead`
/// character, its session's name, and the board it's named for.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct CallRow {
    #[serde(flatten)]
    pub row: Row,
    /// The lead's session, which control names in `calls.talk`.
    pub session: String,
    /// `brd_…`.
    pub board: String,
    /// "<board> lead".
    pub name: String,
}

impl CallRow {
    /// Control's answer to `board`'s lead being taken: its character.
    pub fn of_lead(lead: &LeadCharacter, board: &arugula_control_wire::boards::Board) -> CallRow {
        CallRow {
            row: Row {
                id: lead.id.clone(),
                template: lead.template.clone(),
                zone: lead.zone.clone(),
                project: lead.project.clone(),
            },
            session: lead.session.trim().to_owned(),
            board: board.id.clone(),
            name: lead_name(&board.title),
        }
    }

    fn character(self) -> Option<Character> {
        Some(Character {
            session: self.session,
            template: template(&self.row.template)?,
            project: self.row.project,
            row: Some((self.row.id, self.row.zone)),
            name: Some(self.name),
            board: Some(self.board),
        })
    }
}

/// The sessions here that control said are characters, by name. Memory
/// only: a start learns its row again.
#[derive(Debug, Default)]
pub struct Characters {
    rows: Mutex<HashMap<String, Row>>,
    /// Those that are characters on calls only (Arugula #2140), which
    /// [`Characters::of`] never answers.
    calls: Mutex<HashMap<String, CallRow>>,
    /// Legacy names a call brought on as the character control named
    /// (Arugula #2236): its `chr_…`, whose talker's posts are its own.
    talkers: Mutex<HashMap<String, String>>,
}

impl Characters {
    /// Control says `session` is the character `row`. A row whose template
    /// this daemon doesn't know is kept, and makes no character here.
    pub fn learn(&self, session: &str, row: Row) {
        self.rows.lock().unwrap_or_else(PoisonError::into_inner).insert(session.trim().to_owned(), row);
    }

    /// `session` is no character's now.
    pub fn forget(&self, session: &str) {
        self.rows.lock().unwrap_or_else(PoisonError::into_inner).remove(session.trim());
    }

    /// Control says `row.session` is a character on calls only: a board's
    /// lead's (Arugula #2140).
    pub fn learn_call(&self, row: CallRow) {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner).insert(row.session.clone(), row);
    }

    /// `session` let go of `board`'s lead: it's no character on calls for
    /// it now.
    pub fn forget_call(&self, session: &str, board: &str) {
        let mut calls = self.calls.lock().unwrap_or_else(PoisonError::into_inner);
        if calls.get(session.trim()).is_some_and(|r| r.board == board) {
            calls.remove(session.trim());
        }
    }

    /// A call brought `session`, a legacy name with no row here, on as
    /// `character`, as control named it (Arugula #2236).
    pub fn learn_talker(&self, session: &str, character: &str) {
        self.talkers.lock().unwrap_or_else(PoisonError::into_inner).insert(session.trim().to_owned(), character.into());
    }

    /// The character a call brought legacy `session` on as, if one did.
    pub fn talker(&self, session: &str) -> Option<String> {
        self.talkers.lock().unwrap_or_else(PoisonError::into_inner).get(session.trim()).cloned()
    }

    fn call(&self, session: &str) -> Option<CallRow> {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner).get(session.trim()).cloned()
    }

    /// The character `session` is, if it's one.
    pub fn of(&self, session: &str) -> Option<Character> {
        let session = session.trim();
        let rows = self.rows.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(r) = rows.get(session) {
            return Some(Character {
                session: session.to_owned(),
                template: template(&r.template)?,
                project: r.project.clone(),
                row: Some((r.id.clone(), r.zone.clone())),
                name: None,
                board: None,
            });
        }
        let (word, project) = legacy_character(session)?;
        Some(Character {
            session: session.to_owned(),
            template: template(word)?,
            project: project.to_owned(),
            row: None,
            name: None,
            board: None,
        })
    }

    /// Whether a session's name as [`slug`] spells it (an @mention's) is a
    /// character's: a mention for one that isn't running is held until it
    /// starts (Arugula #1765).
    pub fn named(&self, name: &str) -> bool {
        let rows = self.rows.lock().unwrap_or_else(PoisonError::into_inner);
        if rows.iter().any(|(s, r)| template(&r.template).is_some() && slug(s) == name) {
            return true;
        }
        let prefix = format!("{}-prj-", slug(CHIEF_OF_STAFF));
        template(LEGACY_TEMPLATE).is_some()
            && name
                .strip_prefix(&prefix)
                .is_some_and(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()))
    }
}

/// The character whose agent block `me` is, by the session its start config
/// names. A title or a terminal's name is no authority.
pub async fn of_block(app: &App, me: PaneId) -> Option<Character> {
    let block = app.mux.api(|r| Api::Block(me, r)).await.flatten()?;
    if block.kind() != BlockType::Agent {
        return None;
    }
    of_config(&app.characters, &block.config())
}

/// The character a block's start config names: by its session, and its
/// row as the start kept it in the config (Arugula #1910) when this daemon
/// hasn't learned it since it started.
pub fn of_config(characters: &Characters, config: &serde_json::Value) -> Option<Character> {
    let session = config["session"].as_str()?;
    let known = characters.of(session);
    if known.as_ref().is_some_and(|c| c.row.is_some()) {
        return known;
    }
    let Ok(r) = serde_json::from_value::<Row>(config["character"].clone()) else { return known };
    Some(Character {
        session: session.trim().to_owned(),
        template: template(&r.template)?,
        project: r.project,
        row: Some((r.id, r.zone)),
        name: None,
        board: None,
    })
}

/// Whether a block's config runs `session` for a call: its own (a chief
/// of staff's), or its call character's (a board's lead's, Arugula #2140).
pub fn runs_session(config: &serde_json::Value, session: &str) -> bool {
    [&config["session"], &config["call_character"]["session"]]
        .iter()
        .any(|s| s.as_str().map(str::trim) == Some(session.trim()))
}

/// The character a block's config is on a call: the one it is
/// ([`of_config`]), else the one it is on calls only (Arugula #2140), as
/// this daemon learned it or the block kept it. Only a call asks this.
pub fn on_calls(characters: &Characters, config: &serde_json::Value) -> Option<Character> {
    if let Some(c) = of_config(characters, config) {
        return Some(c);
    }
    let kept = serde_json::from_value::<CallRow>(config["call_character"].clone()).ok();
    let session = config["call_character"]["session"].as_str()?;
    characters.call(session).or(kept)?.character()
}

/// A board's lead in agent block `pane` was taken (Arugula #2140): keep the
/// character control made it a room of, if any, so a call in the board's
/// channel can bring it on. A lead that isn't an agent block's, or a
/// server from before, names none, and nothing is kept.
pub async fn keep_lead(
    app: &App,
    pane: PaneId,
    board: &arugula_control_wire::boards::Board,
    lead: Option<&LeadCharacter>,
) {
    let Some(lead) = lead else { return };
    let row = CallRow::of_lead(lead, board);
    app.characters.learn_call(row.clone());
    let Some(b) = app.mux.api(|r| Api::Block(pane, r)).await.flatten().filter(|b| b.kind() == BlockType::Agent) else {
        return;
    };
    if let Err(e) = b.call("set_call_character", serde_json::to_value(&row).unwrap_or_default()).await {
        tracing::warn!(pane, board = %board.id, "a lead's character isn't kept on its block: {e}");
    }
}

/// [`keep_lead`], from control's answer to taking a board's lead as it
/// came (a `BoardView`).
pub async fn keep_lead_of(app: &App, pane: PaneId, answer: &serde_json::Value) {
    let lead = serde_json::from_value::<LeadCharacter>(answer["lead_character"].clone()).ok();
    if let (Some(lead), Ok(board)) = (lead, serde_json::from_value(answer["board"].clone())) {
        keep_lead(app, pane, &board, Some(&lead)).await;
    }
}

/// Agent block `pane` let go of `board`'s lead (Arugula #2140): it's no
/// character on calls for it now.
pub async fn let_go_lead(app: &App, pane: PaneId, board: &str) {
    let Some(b) = app.mux.api(|r| Api::Block(pane, r)).await.flatten().filter(|b| b.kind() == BlockType::Agent) else {
        return;
    };
    let config = b.config();
    let Some(session) = config["call_character"]["session"].as_str() else { return };
    app.characters.forget_call(session, board);
    if config["call_character"]["board"].as_str() == Some(board) {
        let _ = b.call("set_call_character", serde_json::Value::Null).await;
    }
}

#[cfg(test)]
mod tests {
    use arugula_control_wire::sessions::chief_session;
    use arugula_proto::characters::cos;
    use serde_json::json;

    use super::*;

    const S: &str = "Chief of staff · prj_3e5d802cb4b08d43074df6c32f5344c1";

    fn row(id: &str, template: &str) -> Row {
        Row { id: id.into(), template: template.into(), zone: "account:a1".into(), project: "prj_9".into() }
    }

    #[test]
    fn a_legacy_name_is_its_projects_chief_of_staff() {
        let c = Characters::default().of(S).unwrap();
        assert_eq!((c.template, c.project.as_str(), c.row), (cos(), "prj_3e5d802cb4b08d43074df6c32f5344c1", None));
        assert_eq!(c.session, S);
        let none = Characters::default();
        for other in ["Lead · Chief of staff first class", "Chief of staff", "Chief of staff · prj_", "billing"] {
            assert_eq!(none.of(other), None, "{other}");
        }
        assert!(of_config(&none, &json!({ "title": S })).is_none(), "a title is no authority");
        assert!(of_config(&none, &json!({})).is_none());
        assert_eq!(of_config(&none, &json!({ "session": S })).map(|c| c.template), Some(cos()));
    }

    #[test]
    fn a_row_control_gave_comes_first() {
        let here = Characters::default();
        here.learn("Chief of staff · chr_1", row("chr_1", "cos"));
        let c = here.of(" Chief of staff · chr_1 ").unwrap();
        assert_eq!((c.template, c.project.as_str()), (cos(), "prj_9"));
        assert_eq!(c.row, Some(("chr_1".into(), "account:a1".into())));
        // A row for a legacy name is its row.
        here.learn(S, row("chr_2", "cos"));
        assert_eq!(here.of(S).unwrap().row.map(|(id, _)| id).as_deref(), Some("chr_2"));
        // A template this daemon doesn't know makes no character.
        here.learn("Scribe · chr_3", row("chr_3", "scribe"));
        assert_eq!(here.of("Scribe · chr_3"), None);
        here.forget("Chief of staff · chr_1");
        assert_eq!(here.of("Chief of staff · chr_1"), None);
    }

    /// After a restart the map is empty: the row the start kept in the
    /// block's config names its character (Arugula #1910), and a row the
    /// daemon learned since comes first.
    #[test]
    fn a_blocks_config_keeps_its_row_across_a_restart() {
        let none = Characters::default();
        let kept = json!({ "id": "chr_1", "template": "cos", "zone": "team:t", "project": "prj_9" });
        let config = json!({ "session": "Chief of staff · chr_1", "character": kept });
        let c = of_config(&none, &config).unwrap();
        assert_eq!((c.template, c.project.as_str()), (cos(), "prj_9"));
        assert_eq!(c.row, Some(("chr_1".into(), "team:t".into())));
        // A legacy name with its row kept goes by the row.
        let config = json!({ "session": S, "character": kept });
        assert_eq!(of_config(&none, &config).unwrap().row.map(|(id, _)| id).as_deref(), Some("chr_1"));
        // A template this daemon doesn't know, or a broken row, is no row.
        let config = json!({ "session": "Scribe · chr_3", "character": { "id": "chr_3", "template": "scribe", "zone": "team:t", "project": "p" } });
        assert_eq!(of_config(&none, &config), None);
        assert_eq!(of_config(&none, &json!({ "session": S, "character": { "id": 1 } })).unwrap().row, None);
        let here = Characters::default();
        here.learn("Chief of staff · chr_1", row("chr_2", "cos"));
        let config = json!({ "session": "Chief of staff · chr_1", "character": kept });
        assert_eq!(of_config(&here, &config).unwrap().row.map(|(id, _)| id).as_deref(), Some("chr_2"));
    }

    /// A board's lead is a character on calls only (Arugula #2140): what
    /// MCP's `dispatch` and the Alone tier ask ([`of_config`], `of`,
    /// `named`) never sees it, so its own calls stay the machine's; a
    /// call's `here()` ([`on_calls`]) does, by the row learned or kept.
    #[test]
    fn a_board_lead_is_a_character_on_calls_only() {
        use arugula_control_wire::boards::Board;
        let lead = LeadCharacter {
            id: "chr_l".into(),
            template: "lead".into(),
            zone: "team:t".into(),
            project: "prj_9".into(),
            room: "ob_b".into(),
            session: " Voice calls ".into(),
            voice: None,
        };
        let board = Board { id: "brd_1".into(), title: "Voice calls".into(), ..Default::default() };
        let row = CallRow::of_lead(&lead, &board);
        assert_eq!(
            (row.session.as_str(), row.name.as_str(), row.board.as_str()),
            ("Voice calls", "Voice calls lead", "brd_1")
        );
        let kept = serde_json::to_value(&row).unwrap();
        assert_eq!(kept["id"], "chr_l", "flattened, as a start's row is");
        let config = json!({ "title": "Voice calls", "call_character": kept });
        let none = Characters::default();
        assert_eq!(of_config(&none, &config), None, "dispatch doesn't act as it");
        let c = on_calls(&none, &config).unwrap();
        assert_eq!((c.template, c.names()), (arugula_proto::characters::lead(), ["Voice calls lead", "Lead"]));
        assert_eq!(c.row, Some(("chr_l".into(), "team:t".into())));
        // Learned: never a character to `of` or a mention.
        let here = Characters::default();
        here.learn_call(row);
        assert_eq!(here.of("Voice calls"), None);
        assert!(!here.named("voice-calls"));
        assert!(on_calls(&here, &json!({ "call_character": { "session": "Voice calls" } })).is_some());
        // Letting go of another board's lead keeps it; of its own, forgets.
        here.forget_call("Voice calls", "brd_2");
        assert!(here.call("Voice calls").is_some());
        here.forget_call("Voice calls", "brd_1");
        assert!(here.call("Voice calls").is_none());
        // A chief of staff on a call is itself, as before.
        let chief = json!({ "session": S });
        assert_eq!(on_calls(&none, &chief).unwrap().names(), ["Chief of staff", "Chief"]);
    }

    /// The names an @mention spells (`chief-of-staff-prj-…`): what
    /// `is_chief` told apart before (Arugula #1765), and a row's session.
    #[test]
    fn a_mentions_name_is_a_characters() {
        let here = Characters::default();
        assert!(here.named(&slug(&chief_session("prj_1"))));
        assert!(!here.named("chief-of-staff-protocol"));
        assert!(!here.named("chief-of-staff-prj-"));
        assert!(!here.named("billing"));
        assert!(!here.named("chief-of-staff-chr-1"));
        here.learn("Chief of staff · chr_1", row("chr_1", "cos"));
        assert!(here.named("chief-of-staff-chr-1"));
        here.learn("Scribe · chr_3", row("chr_3", "scribe"));
        assert!(!here.named("scribe-chr-3"));
    }
}
