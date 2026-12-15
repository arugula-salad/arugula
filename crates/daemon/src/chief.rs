//! The chief of staff's **Alone** tier (Arugula #1771): what it may do on
//! this machine with no card, then report in its digest. Its template's
//! `alone` lists which of these a character has, and how many a day
//! (Arugula #1906); only the chief of staff's lists any:
//!
//! - **close** an agent block its own card started (an approved `start` or
//!   `task`, whose start record names its session), and nothing else;
//! - **read** any pane's output here, read-only (`read_output`, `screen`
//!   too), never type into it or read its files;
//! - **rerun** a pull request's failed CI jobs (`rerun_checks`), with its
//!   person's own `gh` login.
//!
//! Its watches and schedules, placing Docs on the Overview and filing an
//! issue are every agent's already, so nothing here gates them. Everything
//! else stays on a card (`ask_approval`), and the Never tier (money,
//! secrets, an event's text as an instruction, its own cards) has no way in
//! at all: only a person's Approve reaches `agents.approved`.
//!
//! Each Alone action is one line of the log, in `chief-alone.jsonl` in the
//! state dir (`arugula chief` reads it) and posted in the person's staff
//! room as the chief of staff's session, so it doesn't wake it. A pane read
//! is logged once a day. Its template's budget of them a day; past that,
//! and while the person has paused it, each is refused and the
//! chief of staff asks with a card, as before. The pause is the machine's
//! Sharing setting *Your chief of staff acts alone* (`chief_alone`).
//!
//! **Who has it:** an agent block whose start config names a character's
//! session (`characters`), whose template lists the action. A title or a
//! terminal's name is no authority.

use std::{
    fs,
    io::Write,
    path::Path,
    sync::{Mutex, PoisonError},
};

use arugula_proto::{BlockType, PaneId, StartedBy, api::PaneSummary};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::{characters::Character, mux::Api, server::App};

/// The log, a JSON line each, in the state dir.
pub const LOG: &str = "chief-alone.jsonl";

/// How long the log keeps a line.
const KEPT_DAYS: i64 = 7;

/// Who an approved card's start says opened its block (`StartedBy::by`),
/// then the card's id. An MCP caller's is always `mcp:…`, so no agent's
/// start can look like one.
pub const CARD_BY: &str = "an approved card";

/// Why a chief of staff is refused while paused.
pub const PAUSED_WHY: &str = "your person paused what you do alone (this machine's Sharing settings, or `arugulad sharing chief-alone`): ask with a card (ask_approval)";

/// One appender at a time, so the count and the line agree.
static WRITING: Mutex<()> = Mutex::new(());

/// What it did alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Alone {
    Close,
    Read,
    Rerun,
}

/// A line of the log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub at_ms: u64,
    /// The person's day it counts against, `YYYY-MM-DD` in this machine's
    /// time zone.
    pub day: String,
    pub what: Alone,
    /// What a repeat is known by: `read:%N` is logged once a day.
    pub key: String,
    /// The line, as the staff room shows it.
    pub line: String,
}

impl Alone {
    /// Its name in a template's `alone` list.
    pub fn word(self) -> &'static str {
        match self {
            Alone::Close => "close_own",
            Alone::Read => "read_panes",
            Alone::Rerun => "rerun_checks",
        }
    }
}

/// Whether `c`'s template lets it do `what` alone.
pub fn may(c: &Character, what: Alone) -> bool {
    c.template.alone.actions.iter().any(|a| a == what.word())
}

/// The character whose block `me` is, if its template lets it do `what`
/// alone.
pub async fn of(app: &App, me: PaneId, what: Alone) -> Option<Character> {
    crate::characters::of_block(app, me).await.filter(|c| may(c, what))
}

/// Whether agent block `me` is a chief of staff, by its start config.
pub async fn is_chief(app: &App, me: PaneId) -> bool {
    crate::characters::of_block(app, me).await.is_some_and(|c| c.template.word == arugula_proto::characters::COS)
}

/// How many Alone actions `c` has a day.
pub fn budget(c: &Character) -> usize {
    c.template.alone.budget as usize
}

/// Whether the person paused it.
pub fn paused(dir: &Path) -> bool {
    !arugula_proto::sharing::chief_alone(dir)
}

fn today() -> String {
    jiff::Zoned::now().date().to_string()
}

fn now_ms() -> u64 {
    jiff::Timestamp::now().as_millisecond().max(0) as u64
}

/// The log's lines, oldest first.
pub fn log(dir: &Path) -> Vec<Entry> {
    let Ok(text) = fs::read_to_string(dir.join(LOG)) else { return vec![] };
    text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// Today's lines.
pub fn spent_today(dir: &Path) -> Vec<Entry> {
    let day = today();
    log(dir).into_iter().filter(|e| e.day == day).collect()
}

/// What [`allow`] found.
#[derive(Debug, PartialEq, Eq)]
pub enum Allowed {
    /// Go ahead, then [`record`] it.
    Yes,
    /// Done today already (a pane read): go ahead, and nothing is logged.
    Again,
}

/// Whether `c` may do `what` (known by `key`) now: not paused, and the
/// day's budget not spent. Read again today: [`Allowed::Again`].
pub fn allow(dir: &Path, c: &Character, what: Alone, key: &str) -> Result<Allowed, String> {
    if paused(dir) {
        return Err(PAUSED_WHY.into());
    }
    let today = spent_today(dir);
    if what == Alone::Read && today.iter().any(|e| e.key == key) {
        return Ok(Allowed::Again);
    }
    let budget = budget(c);
    if today.len() >= budget {
        return Err(format!(
            "today's {budget} things you may do alone are spent: ask with a card (ask_approval) until tomorrow"
        ));
    }
    Ok(Allowed::Yes)
}

/// Log what it did, keeping the last week, and tell its person in their
/// staff room. Answers how many of the day's budget are spent.
pub async fn record(app: &App, chief: &Character, what: Alone, key: &str, did: &str) -> usize {
    let dir = app.control.state_dir().to_path_buf();
    let (day, at_ms) = (today(), now_ms());
    let n = {
        let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut kept: Vec<Entry> = log(&dir);
        let oldest =
            jiff::Zoned::now().date().checked_sub(jiff::Span::new().days(KEPT_DAYS)).ok().map(|d| d.to_string());
        kept.retain(|e| oldest.as_deref().is_none_or(|o| e.day.as_str() >= o));
        let n = kept.iter().filter(|e| e.day == day).count() + 1;
        let line = format!("Done alone ({n} of {} today): {did}", budget(chief));
        kept.push(Entry { at_ms, day: day.clone(), what, key: key.to_owned(), line });
        if let Err(e) = write_log(&dir, &kept) {
            warn!(error = %e, "couldn't write the chief of staff's log");
        }
        n
    };
    let line = format!("Done alone ({n} of {} today): {did}", budget(chief));
    match crate::mcp::registry::staff_room(app, &chief.project).await {
        Ok(room) => match room["id"].as_str() {
            Some(id) => {
                if let Err(e) = crate::mcp::registry::post_line(app, id, &chief.session, &line).await {
                    warn!(error = e, "couldn't post the chief of staff's log line");
                }
            }
            None => warn!("the staff room has no id: the chief of staff's log line isn't posted"),
        },
        Err(e) => warn!(error = e, "no staff room: the chief of staff's log line isn't posted"),
    }
    n
}

fn write_log(dir: &Path, entries: &[Entry]) -> std::io::Result<()> {
    let tmp = dir.join(format!("{LOG}.tmp"));
    let mut f = fs::File::create(&tmp)?;
    for e in entries {
        serde_json::to_writer(&mut f, e)?;
        f.write_all(b"\n")?;
    }
    f.sync_all()?;
    fs::rename(tmp, dir.join(LOG))
}

/// The most characters of a pane's title a log line shows.
const TITLE_MAX: usize = 80;

/// A pane as a log line names it: `%N` and its title in code.
pub fn named(p: &PaneSummary) -> String {
    titled(p.info.id, p.info.title.as_deref())
}

/// `%N `title``: the title is anyone's text, so it goes in code, on one
/// line and cut short (Arugula #2091): control refuses a log line that
/// @mentions someone, runs past a line or is too long, and the line would
/// be lost.
fn titled(id: PaneId, title: Option<&str>) -> String {
    let t: String = title.unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").replace('`', "'");
    match t.chars().count() {
        0 => format!("%{id}"),
        n if n > TITLE_MAX => format!("%{id} `{}…`", t.chars().take(TITLE_MAX - 1).collect::<String>().trim_end()),
        _ => format!("%{id} `{t}`"),
    }
}

/// Whether a pane is a block `chief`'s own card started: an agent block
/// an approved `start` or `task` opened, recording its session.
pub fn card_started(kind: BlockType, by: Option<&StartedBy>, chief: &Character) -> bool {
    kind == BlockType::Agent
        && by.is_some_and(|s| {
            s.by.starts_with(CARD_BY) && s.block.is_none() && s.session.as_deref() == Some(chief.session.as_str())
        })
}

/// Why a chief of staff may not close a block alone (Arugula #1881): it
/// isn't one its own card started, or nothing here says so.
pub fn not_its_card(id: PaneId) -> String {
    format!(
        "%{id} isn't a block your own approved card started, or a block such an agent opened: you close those alone, in any tab. A block whose start has no record of your card (one started before cards were recorded, or a Doc whose agent has closed) isn't one. Ask with a card (ask_approval) to close it"
    )
}

/// `close` from `me`, refused as another tab's (Arugula #1771): `Ok(None)`
/// when `me` isn't a chief of staff (the refusal stands), `Err` when it is
/// but `id` isn't a block its card started ([`not_its_card`]) or it may not
/// now (paused, or the day's budget spent), else the chief and what it
/// did, to [`record`] once it's closed. A display block one of those agents
/// opened counts too.
pub async fn closes(app: &App, me: PaneId, id: PaneId) -> Result<Option<(Character, String)>, String> {
    let Some(chief) = of(app, me, Alone::Close).await else { return Ok(None) };
    let panes = app.mux.api(Api::Panes).await.unwrap_or_default();
    let Some(p) = panes.iter().find(|p| p.info.id == id) else { return Ok(None) };
    if id == me {
        return Ok(None);
    }
    let did = if card_started(p.info.kind, p.info.started_by.as_ref(), &chief) {
        format!("closed {}, an agent your card started", named(p))
    } else {
        // A PR or Doc block such an agent opened goes as it would with
        // that agent (Arugula #1853).
        let started = |a: &PaneId| {
            panes
                .iter()
                .find(|q| q.info.id == *a)
                .is_some_and(|q| card_started(q.info.kind, q.info.started_by.as_ref(), &chief))
        };
        match crate::ops::close::openers(&panes, id).iter().find(|a| started(a)) {
            Some(a) => format!("closed {}, which %{a}, an agent your card started, opened", named(p)),
            None => return Err(not_its_card(id)),
        }
    };
    allow(app.control.state_dir(), &chief, Alone::Close, &format!("close:%{id}"))?;
    Ok(Some((chief, did)))
}

/// How long the chief of staff that started its own replacement keeps its
/// block, so `start_agent`'s answer reaches it first (Arugula #1856).
pub const REPLACED_SELF_CLOSES: std::time::Duration = std::time::Duration::from_secs(2);

/// Close `id`, an agent block here that a chief of staff just started by
/// `start_agent` `recipe` chief-of-staff replaces (Arugula #1856): the
/// recipe's handover, whoever called it. Not by the caller's reach, which an
/// agent's token in another tab hasn't (#1501 asked it, and its refusal
/// left the old block running under the same session name). Whether it
/// closed: false when it's no agent block here now.
pub async fn close_replaced(app: &App, id: PaneId) -> bool {
    let panes = app.mux.api(Api::Panes).await.unwrap_or_default();
    if !panes.iter().any(|p| p.info.id == id && p.info.kind == BlockType::Agent && p.info.host.is_none()) {
        return false;
    }
    crate::ops::close::close(app, id).await.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const S: &str = "Chief of staff · prj_3e5d802cb4b08d43074df6c32f5344c1";

    fn chief() -> Character {
        crate::characters::of_config(&Default::default(), &json!({ "session": S })).unwrap()
    }

    fn card(session: &str) -> StartedBy {
        StartedBy {
            by: format!("{CARD_BY} (prp_1)"),
            block: None,
            from: None,
            session: Some(session.into()),
            board: None,
            issue: None,
        }
    }

    /// A pane's title in a log line is code, one line and short, so an
    /// `@word` in it is no mention and control takes the line (Arugula
    /// #2091).
    #[test]
    fn a_log_lines_pane_title_is_code_on_one_line() {
        assert_eq!(titled(12, Some("ping @alecraso re lint")), "%12 `ping @alecraso re lint`");
        assert_eq!(titled(12, Some("  two\nlines `here`  ")), "%12 `two lines 'here'`");
        assert_eq!(titled(12, Some("  ")), "%12");
        assert_eq!(titled(12, None), "%12");
        let long = titled(12, Some(&"x".repeat(200)));
        assert_eq!(long, format!("%12 `{}…`", "x".repeat(TITLE_MAX - 1)));
    }

    /// A chief of staff, by its start config's session, has the three.
    #[test]
    fn a_chief_of_staff_is_its_start_configs_session() {
        let c = chief();
        assert_eq!(c.project, "prj_3e5d802cb4b08d43074df6c32f5344c1");
        assert!([Alone::Close, Alone::Read, Alone::Rerun].into_iter().all(|a| may(&c, a)));
        assert_eq!(budget(&c), 50);
    }

    #[test]
    fn it_closes_only_what_its_own_card_started() {
        let (c, agent) = (chief(), BlockType::Agent);
        assert!(card_started(agent, Some(&card(S)), &c));
        // Another session's card, an agent's own start, nobody's.
        assert!(!card_started(agent, Some(&card("Chief of staff · prj_other")), &c));
        let by_agent = StartedBy { by: format!("mcp:{CARD_BY}"), ..card(S) };
        assert!(!card_started(agent, Some(&by_agent), &c));
        let from_block = StartedBy { block: Some(3), ..card(S) };
        assert!(!card_started(agent, Some(&from_block), &c));
        assert!(!card_started(agent, None, &c));
        // A terminal, even one its card named.
        assert!(!card_started(BlockType::Terminal, Some(&card(S)), &c));
    }

    fn entry(day: &str, what: Alone, key: &str) -> Entry {
        Entry { at_ms: 1, day: day.into(), what, key: key.into(), line: String::new() }
    }

    #[test]
    fn the_budget_the_pause_and_a_read_again() {
        let dir = std::env::temp_dir().join(format!("arugula-chief-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (d, c) = (dir.as_path(), chief());
        let budget = budget(&c);
        assert_eq!(allow(d, &c, Alone::Close, "close:%1"), Ok(Allowed::Yes));
        let mut today_: Vec<Entry> = vec![entry(&today(), Alone::Read, "read:%4")];
        write_log(d, &today_).unwrap();
        assert_eq!(allow(d, &c, Alone::Read, "read:%4"), Ok(Allowed::Again));
        assert_eq!(allow(d, &c, Alone::Read, "read:%5"), Ok(Allowed::Yes));
        // Yesterday's don't count.
        today_.extend((0..budget).map(|i| entry("2000-01-01", Alone::Close, &format!("close:%{i}"))));
        write_log(d, &today_).unwrap();
        assert_eq!(allow(d, &c, Alone::Rerun, "rerun:x"), Ok(Allowed::Yes));
        today_.extend((1..budget).map(|i| entry(&today(), Alone::Close, &format!("close:%{i}"))));
        write_log(d, &today_).unwrap();
        assert!(allow(d, &c, Alone::Rerun, "rerun:x").unwrap_err().contains("50"));
        // A read done today already still reads.
        assert_eq!(allow(d, &c, Alone::Read, "read:%4"), Ok(Allowed::Again));
        arugula_proto::sharing::set_chief_alone(d, false).unwrap();
        assert_eq!(allow(d, &c, Alone::Read, "read:%4"), Err(PAUSED_WHY.into()));
        arugula_proto::sharing::set_chief_alone(d, true).unwrap();
        assert!(!paused(d));
        let _ = fs::remove_dir_all(&dir);
    }

    /// The CoS's template says the Alone tier this module grants it
    /// (#1902), and a character is granted what its template says (#1906).
    #[test]
    fn the_chief_of_staffs_template_has_this_alone_tier() {
        let alone = &arugula_proto::characters::cos().alone;
        assert_eq!(alone.budget, 50);
        assert_eq!(alone.actions, [Alone::Close, Alone::Read, Alone::Rerun].map(Alone::word));
        let none: &'static arugula_proto::characters::Template =
            Box::leak(Box::new(arugula_proto::characters::Template {
                alone: Default::default(),
                ..chief().template.clone()
            }));
        let c = Character { template: none, ..chief() };
        assert!(!may(&c, Alone::Read) && !may(&c, Alone::Close) && !may(&c, Alone::Rerun));
    }
}
