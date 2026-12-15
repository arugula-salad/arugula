//! A chief of staff on an older recipe, or beside another one for the same
//! home (Arugula #2167). Its recipe is only its first prompt, so a block
//! started before an update keeps the instructions it started with, and
//! nothing said so: one started before Characters made no notes Doc, and
//! ran on beside the newer one.
//!
//! - **Its recipe:** a start keeps a [`mark`] of the recipe in the block's
//!   config (`recipe_mark`). A wake of a chief of staff whose mark isn't
//!   the current recipe's, or that has none (started before marks: a block
//!   doesn't keep its first prompt, so which one it got is unknown), carries
//!   the current recipe first, as what replaces its first prompt's
//!   instructions: its step 1 then makes and pins the notes Doc when none
//!   is pinned. The block's mark moves on, so it's given once. Its person
//!   is told in their staff room in one line only for a block from before
//!   Characters (no `character` in its config), once.
//! - **Two for one home:** a wake of a chief of staff that finds another
//!   agent block here that is the same home's chief of staff ([`same_home`])
//!   tells its person in their staff room which panes, once per daemon run.
//!   Nothing is closed for them: a start closes the ones it replaces.
//!
//! Both are only for the session that leads its room (Arugula #2234): a
//! block that stood down for another session, here or on another machine,
//! is woken with what woke it alone, and posts nothing. Its recipe line
//! names that lead.
//!
//! The lines are posted as the chief of staff's session, so they wake no
//! one.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex, PoisonError},
};

use arugula_control_wire::chat::ChatRoomLead;
use arugula_proto::{
    BlockType, PaneId,
    characters::{COS, cos},
};
use sha2::{Digest, Sha256};
use tracing::warn;

use crate::{
    block::Block,
    characters::{Character, of_config},
    mux::Api,
    server::App,
};

/// Panes given the current recipe in this run, and pairs already told of,
/// so two wakes at once give it once.
static GIVEN: Mutex<Option<HashSet<(PaneId, String)>>> = Mutex::new(None);
static TOLD: Mutex<Option<HashSet<(PaneId, PaneId)>>> = Mutex::new(None);

/// What a recipe's text is known by: the start of its SHA-256, in hex.
pub fn mark(recipe: &str) -> String {
    hex::encode(&Sha256::digest(recipe.trim_end().as_bytes())[..8])
}

/// The current chief of staff recipe's [`mark`].
pub fn current() -> String {
    mark(cos().body)
}

/// Whether a chief of staff block's config runs the current recipe, by its
/// mark.
pub fn on_current(config: &serde_json::Value) -> bool {
    config["recipe_mark"].as_str() == Some(current().as_str())
}

/// What a wake of a chief of staff on an older recipe starts with, before
/// what woke it.
pub fn updated(text: &str) -> String {
    format!(
        "Arugula gives you its current chief of staff recipe (Arugula #2167): you started on an older one, or \
         before Arugula kept track. These are your standing instructions from now on, in place of your first prompt's wherever they differ. Do this wake by them, from \
         \"Each wake\" step 1: with no notes Doc pinned, make it as step 1 says.\n\n{}\n\n---\n\nWhat woke you:\n\n{text}",
        cos().body.trim_end()
    )
}

/// Whether two chiefs of staff serve one home: the same session, the same
/// character's row in the same zone (in a team's, for the same project:
/// each team project is a home of its own), or one from before rows
/// (`Chief of staff · prj_…`) for the other's project. One character is
/// the chief of staff of each of its person's zones, so its team
/// project's and its personal one are two homes (Arugula #2233).
pub fn same_home(a: &Character, b: &Character) -> bool {
    if a.template.word != COS || b.template.word != COS {
        return false;
    }
    match (&a.row, &b.row) {
        _ if a.session.eq_ignore_ascii_case(&b.session) => true,
        (Some((x, zx)), Some((y, zy))) => x == y && zx == zy && (zx.starts_with("account:") || a.project == b.project),
        _ => a.project == b.project,
    }
}

/// `text`, a wake of agent block `pane` (`b`), as it goes in: the current
/// recipe first when it's a chief of staff on an older one. Tells its
/// person of that, and of another chief of staff block here for its home.
/// Only for the session that leads its room (Arugula #2234): one that
/// stood down is woken with `text` alone, and says nothing.
pub async fn on_wake(app: &App, pane: PaneId, b: &Arc<dyn Block>, text: String) -> String {
    let config = b.config();
    let Some(chief) = of_config(&app.characters, &config).filter(|c| c.template.word == COS) else { return text };
    let others = others_here(app, pane, &chief).await;
    let now = current();
    let behind = !on_current(&config) && !seen(&GIVEN, &(pane, now.clone()));
    if others.is_empty() && !behind {
        return text;
    }
    let room = match room_of(app, &chief).await {
        Ok(room) => Some(room),
        Err(e) => {
            warn!(pane, error = e, "a chief of staff's room isn't read: nothing is posted there");
            None
        }
    };
    let lead = room.as_ref().and_then(lead_of);
    let session = crate::agent_mentions::session_name(app, pane).await.unwrap_or_else(|| chief.session.clone());
    let machine = app.control.enrolled().map(|e| e.keys.id());
    if lead.as_ref().is_some_and(|l| !is_me(l, machine.as_deref(), &session)) {
        return text;
    }
    let room = room.as_ref().and_then(|r| r["id"].as_str()).map(str::to_owned);
    if !others.is_empty()
        && let Some(room) = &room
    {
        tell_beside(app, room, pane, &chief, &others).await;
    }
    if !behind || !first(&GIVEN, (pane, now.clone())) {
        return text;
    }
    // Its mark first: one that can't keep it would be given the whole
    // recipe on every wake.
    if let Err(e) = b.call("set_recipe_mark", serde_json::json!({ "mark": now })).await {
        warn!(pane, error = %e, "a chief of staff's recipe mark isn't kept: its wake goes in as it is");
        return text;
    }
    // One line a block, and only for one from before Characters (no
    // `character`, no mark): a Characters-era block from before marks may
    // be on the current recipe already, so it's marked without a word. It
    // names the room's lead, so only one that leads it says it.
    if config["recipe_mark"].is_null()
        && config["character"].is_null()
        && let (Some(room), Some(lead)) = (&room, &lead)
    {
        say(app, room, &chief, &recipe_line(lead, pane)).await;
    }
    updated(&text)
}

/// The session leading a chief of staff's room, as control answers the
/// room: none when nobody leads it.
fn lead_of(room: &serde_json::Value) -> Option<ChatRoomLead> {
    serde_json::from_value::<ChatRoomLead>(room["lead"].clone()).ok().filter(|l| !l.session.trim().is_empty())
}

/// Whether `lead` is session `session` on this machine (`machine`).
fn is_me(lead: &ChatRoomLead, machine: Option<&str>, session: &str) -> bool {
    machine == Some(lead.machine.as_str()) && lead.session.trim().eq_ignore_ascii_case(session.trim())
}

/// What a chief of staff's person is told when it's given the current
/// recipe: the room's lead, by its session and machine, and its pane.
fn recipe_line(lead: &ChatRoomLead, pane: PaneId) -> String {
    let session = lead.session.trim();
    match lead.machine_name.trim() {
        "" => format!("Your chief of staff, {session} (%{pane}), now runs the current recipe."),
        machine => format!("Your chief of staff, {session} on {machine} (%{pane}), now runs the current recipe."),
    }
}

/// The room `chief` leads, with its lead: its character's room, or its
/// person's staff room in its project for one from before Characters.
async fn room_of(app: &App, chief: &Character) -> Result<serde_json::Value, String> {
    if chief.row.is_none() {
        return crate::mcp::registry::staff_room(app, &chief.project).await;
    }
    let row = crate::mcp::registry::character(app, &chief.template.word, &chief.project).await?;
    Ok(row["room"].clone())
}

/// The other agent blocks here that are `chief`'s home's chief of staff.
async fn others_here(app: &App, pane: PaneId, chief: &Character) -> Vec<PaneId> {
    let panes = app.mux.api(Api::Panes).await.unwrap_or_default();
    let mut out = vec![];
    for p in panes.iter().filter(|p| p.info.id != pane && p.info.kind == BlockType::Agent && p.info.host.is_none()) {
        let Some(other) = app.mux.api(|r| Api::Block(p.info.id, r)).await.flatten() else { continue };
        if of_config(&app.characters, &other.config()).is_some_and(|o| same_home(chief, &o)) {
            out.push(p.info.id);
        }
    }
    out
}

/// Tell `chief`'s person that `others` are its home's chiefs of staff too,
/// once for each pair.
async fn tell_beside(app: &App, room: &str, pane: PaneId, chief: &Character, others: &[PaneId]) {
    let new: Vec<PaneId> = others.iter().copied().filter(|o| first(&TOLD, (pane.min(*o), pane.max(*o)))).collect();
    if new.is_empty() {
        return;
    }
    let mut all: Vec<String> = std::iter::once(pane).chain(new).map(|p| format!("%{p}")).collect();
    all.sort();
    let line = format!(
        "{} chiefs of staff for this home run on this machine: {}. Each one wakes on your posts and its own \
         watches. Close all but one, or Restart from the ⋯, which closes the others.",
        all.len(),
        all.join(", ")
    );
    say(app, room, chief, &line).await;
}

/// Whether `set` has `key` already.
fn seen<K: std::hash::Hash + Eq>(set: &Mutex<Option<HashSet<K>>>, key: &K) -> bool {
    set.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(|s| s.contains(key))
}

/// Whether `key` is new to `set`, keeping it.
fn first<K: std::hash::Hash + Eq>(set: &Mutex<Option<HashSet<K>>>, key: K) -> bool {
    set.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashSet::new).insert(key)
}

/// Post `line` in `chief`'s room, as its session.
async fn say(app: &App, room: &str, chief: &Character, line: &str) {
    if let Err(e) = crate::mcp::registry::post_line(app, room, &chief.session, line).await {
        warn!(error = e, "couldn't tell a chief of staff's person of its recipe");
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::characters::Characters;

    const S: &str = "Chief of staff · prj_3e5d802cb4b08d43074df6c32f5344c1";

    fn chief(config: serde_json::Value) -> Character {
        of_config(&Characters::default(), &config).unwrap()
    }

    fn row(id: &str, project: &str) -> serde_json::Value {
        in_zone(id, "account:a1", project)
    }

    fn in_zone(id: &str, zone: &str, project: &str) -> serde_json::Value {
        json!({ "id": id, "template": "cos", "zone": zone, "project": project })
    }

    /// A start's recipe is the current one; a mark of another text isn't,
    /// and neither is a block from before marks.
    #[test]
    fn a_block_is_on_the_current_recipe_by_its_mark() {
        assert_eq!(current(), mark(&format!("{}\n\n", cos().body)), "trailing space isn't the recipe");
        assert_eq!(current().len(), 16);
        assert!(on_current(&json!({ "recipe_mark": current() })));
        assert!(!on_current(&json!({ "recipe_mark": mark("an older recipe") })));
        assert!(!on_current(&json!({ "session": S })));
        let woke = updated("Message from your person");
        assert!(woke.contains(cos().body.trim_end()) && woke.ends_with("Message from your person"));
    }

    /// The same home: one row, one session, or a pre-Characters name for
    /// the row's project. Another home's is not.
    #[test]
    fn two_chiefs_of_staff_serve_one_home() {
        let legacy = chief(json!({ "session": S }));
        let mine = chief(
            json!({ "session": "Chief of staff · chr_1", "character": row("chr_1", "prj_3e5d802cb4b08d43074df6c32f5344c1") }),
        );
        let again = chief(json!({ "session": "Chief of staff · chr_1", "character": row("chr_1", "prj_x") }));
        let theirs = chief(json!({ "session": "Chief of staff · chr_2", "character": row("chr_2", "prj_y") }));
        let other_legacy = chief(json!({ "session": "Chief of staff · prj_other" }));
        assert!(same_home(&legacy, &mine) && same_home(&mine, &legacy));
        assert!(same_home(&mine, &again));
        assert!(same_home(&legacy, &chief(json!({ "session": S }))));
        assert!(!same_home(&mine, &theirs));
        assert!(!same_home(&legacy, &other_legacy));
        assert!(!same_home(&theirs, &other_legacy));
    }

    /// Arugula #2233: one character is its person's chief of staff in each
    /// zone, as cloud names it: its team project's and its personal one are
    /// two homes, and so are two team projects'. Two in one home still are
    /// one, whatever personal project each started from.
    #[test]
    fn a_team_chief_of_staff_and_a_personal_one_are_two_homes() {
        let personal = |project: &str| {
            chief(json!({ "session": "Chief of staff · chr_1", "character": in_zone("chr_1", "account:a1", project) }))
        };
        let team = |project: &str| {
            chief(
                json!({ "session": format!("Chief of staff · {project}"), "character": in_zone("chr_1", "team:t1", project) }),
            )
        };
        assert!(!same_home(&team("prj_t"), &personal("prj_p")) && !same_home(&personal("prj_p"), &team("prj_t")));
        assert!(!same_home(&team("prj_t"), &team("prj_u")));
        assert!(same_home(&team("prj_t"), &team("prj_t")));
        assert!(same_home(&personal("prj_p"), &personal("prj_q")));
        // A personal one renamed since (its session by a project's id, from
        // before #1909) is its zone's home all the same.
        let renamed =
            chief(json!({ "session": "Chief of staff · prj_q", "character": in_zone("chr_1", "account:a1", "prj_q") }));
        assert!(same_home(&personal("prj_p"), &renamed));
    }

    /// Arugula #2234: a room's lead is its session on its machine; another
    /// machine's, or another session here, isn't this block. Its recipe
    /// line names the lead.
    #[test]
    fn the_rooms_lead_is_this_session_on_this_machine() {
        assert!(lead_of(&json!({ "id": "dm_1" })).is_none(), "nobody leads it");
        assert!(
            lead_of(&json!({ "id": "dm_1", "lead": { "machine": "m1", "machine_name": "", "session": " " } }))
                .is_none()
        );
        let room = json!({ "id": "dm_1", "lead": { "machine": "m1", "machine_name": "geek", "session": S } });
        let lead = lead_of(&room).unwrap();
        assert!(is_me(&lead, Some("m1"), &S.to_uppercase()));
        assert!(!is_me(&lead, Some("m2"), S), "another machine's");
        assert!(!is_me(&lead, Some("m1"), "Chief of staff · chr_1"), "another session here");
        assert!(!is_me(&lead, None, S), "not enrolled");
        assert_eq!(
            recipe_line(&lead, 57),
            format!("Your chief of staff, {S} on geek (%57), now runs the current recipe.")
        );
        let hosted = ChatRoomLead { machine: String::new(), machine_name: String::new(), session: "ses_1".into() };
        assert_eq!(recipe_line(&hosted, 3), "Your chief of staff, ses_1 (%3), now runs the current recipe.");
    }

    #[test]
    fn a_key_is_first_once() {
        let set = Mutex::new(None);
        assert!(first(&set, (1, 2)));
        assert!(!first(&set, (1, 2)));
        assert!(first(&set, (2, 1)));
    }
}
