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

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
};

use arugula_control_wire::sessions::{CHIEF_OF_STAFF, LEGACY_TEMPLATE, legacy_character};
use arugula_proto::{
    BlockType, PaneId,
    characters::{Template, template},
};

use crate::{agent_mentions::slug, mux::Api, server::App};

/// A character's row, as control has it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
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
}

/// The sessions here that control said are characters, by name. Memory
/// only: a start learns its row again.
#[derive(Debug, Default)]
pub struct Characters {
    rows: Mutex<HashMap<String, Row>>,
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
            });
        }
        let (word, project) = legacy_character(session)?;
        Some(Character {
            session: session.to_owned(),
            template: template(word)?,
            project: project.to_owned(),
            row: None,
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
    })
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
