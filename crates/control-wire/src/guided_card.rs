//! The card a guided session's end makes (Arugula #2243, the Guided
//! sessions Doc's "After the call"): one approval card for its runner, with
//! a summary (each step passed, snagged, skipped or not run, and its time
//! against its budget) and one proposed row per snag or note, in the
//! tester's words, with its step's context, a "Done when" and its time in
//! the recording. The runner unticks, edits or merges rows, then files them
//! on a board in one approval; the summary and what was filed are posted on
//! the guided session's findings issue.
//!
//! - **Who makes it:** control, as the guided session ends (End, or the
//!   call ending), from the session and its log ([`card`]): no agent
//!   and no model, so it's there however the call ended.
//! - **Where it is:** an approval card ([`CARD_ACTION`]) in the runner's
//!   staff room and Needs you, drawn from [`GuidedCard`]
//!   (`sessions::ChatProposal::guided`). The guided session names it
//!   ([`GuidedCardRef`]).
//! - **Its answer:** Approve with a [`GuidedFile`] (`ChatAskAnswer::guided`,
//!   `InboxMark::guided`): the rows kept, as edited and merged
//!   ([`GuidedCard::filing`]), and the board. Each becomes a native issue in
//!   the board's project and a row on the board, its body
//!   [`GuidedCard::issue_body`]; [`GuidedCard::summary_markdown`] is posted
//!   on the findings issue. Deny files nothing and posts the summary;
//!   Dismiss (Arugula #2355) files nothing and posts nothing.
//! - **Clips** (Arugula #2244): when the guided session's screen was
//!   recorded, the machine holding the recording cuts a clip
//!   ([`CLIP_BEFORE_MS`] before each snag and note to [`CLIP_AFTER_MS`]
//!   after it, [`clip_spans`]) and a still once it ends, and sends them;
//!   they're the card's [`GuidedCard::clips`], each by the log entry it's
//!   around, so a row edited or merged keeps its own ([`GuidedCard::clips_of`]).
//!   A filed row's clips are posted in its issue's thread ([`clip_comment`]).

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::guided::{EntryKind, GuidedBy, GuidedEntry, GuidedSession, GuidedStep, StepState, cut, plain};

/// The `action` of a guided session's card (`ChatProposal::action`).
pub const CARD_ACTION: &str = "guided_findings";
/// The most rows a card proposes: the first snags and notes past it are
/// left to the findings issue's summary.
pub const ROWS_MAX: usize = 100;
/// The most characters of a row's title.
pub const ROW_TITLE_MAX: usize = 200;
/// The most characters of a row's words or its "Done when".
pub const ROW_TEXT_MAX: usize = 4_000;
/// How long a title made from the tester's words is, before it's cut at a
/// word and ends in "…".
const TITLE_WORDS: usize = 90;
/// How far before a snag or note its clip starts: what led up to it, since
/// a snag is said just after it's seen.
pub const CLIP_BEFORE_MS: u64 = 20_000;
/// How far after a snag or note its clip ends.
pub const CLIP_AFTER_MS: u64 = 10_000;

/// A guided session's card, as its session names it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedCardRef {
    /// The card, `prp_…`.
    pub ask: String,
    /// Whose it is: the account that answers it.
    pub person: String,
    /// The staff room it's in, and its message there.
    pub room: String,
    pub seq: i64,
    /// How many rows it proposes.
    #[serde(default)]
    pub rows: u32,
    /// `open`, `approved` (rows filed), `denied`, `dismissed` (nothing filed
    /// or posted, Arugula #2355) or `failed`.
    #[serde(default)]
    pub state: String,
}

/// What a guided session's card shows and files (`sessions::ChatProposal::guided`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedCard {
    /// The guided session, `gds_…`.
    pub session: String,
    /// The room whose call it was on.
    pub room: String,
    pub title: String,
    pub started_at: u64,
    pub ended_at: u64,
    pub summary: GuidedSummary,
    /// The proposed rows, in the order they were said.
    #[serde(default)]
    pub rows: Vec<GuidedRow>,
    /// Snags and notes past [`ROWS_MAX`], left out of `rows`.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<u32>"))]
    pub more: u32,
    /// The board its rows go on: the guided session's findings board.
    /// None: the person picks one of `boards`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub board: Option<GuidedPlace>,
    /// The boards of the project its person may add rows to, to file on
    /// another: open ones, newest first. Control's, set when it's drawn.
    #[serde(default)]
    pub boards: Vec<GuidedPlace>,
    /// The findings issue its summary is posted on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub issue: Option<GuidedPlace>,
    /// Its times are in the recording (one was marked), not the session.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub recording: bool,
    /// Once it was answered: the board its rows went on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub filed_on: Option<GuidedPlace>,
    /// The recording's clips as they come from its machine (Arugula
    /// #2244), each by the log entry it's around ([`GuidedClip::seq`]),
    /// oldest entry first: a row's are its marks' ([`GuidedCard::clips_of`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<GuidedClip>>"))]
    pub clips: Vec<GuidedClip>,
    /// Why the recording's machine made no clips, as it said
    /// ([`crate::guided::GuidedClipsNote`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub clips_note: Option<String>,
}

/// A board or an issue a card names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedPlace {
    /// `brd_…` or `iss_…`.
    pub id: String,
    #[serde(default)]
    pub title: String,
    /// An issue's number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub number: Option<u64>,
}

/// How a guided session went.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedSummary {
    pub passed: u32,
    pub snagged: u32,
    pub skipped: u32,
    /// Steps never marked: still open, to run next time.
    pub not_run: u32,
    /// From its start to its end, in ms.
    pub took_ms: u64,
    /// Its steps' budgets added up, in ms, when any step has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub budget_ms: Option<u64>,
    /// Each step, in order.
    #[serde(default)]
    pub steps: Vec<GuidedStepTime>,
}

impl GuidedSummary {
    /// The steps the next run starts on: skipped, or not run.
    pub fn left(&self) -> impl Iterator<Item = &GuidedStepTime> {
        self.steps.iter().filter(|s| matches!(s.state, StepState::Open | StepState::Skipped))
    }
}

/// One step's state and time, for a summary.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedStepTime {
    pub id: String,
    pub title: String,
    pub state: StepState,
    /// How long it was the current step, in ms: 0 when it never was.
    pub spent_ms: u64,
    /// Its budget, in ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub budget_ms: Option<u64>,
}

impl GuidedStepTime {
    /// It took longer than its budget.
    pub fn over(&self) -> bool {
        self.budget_ms.is_some_and(|b| self.spent_ms > b)
    }
}

/// One proposed row: a snag or a note (or several, merged).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedRow {
    /// `r1`, `r2`…: its place on the card.
    pub id: String,
    /// `snagged` or `note`: its first mark's.
    pub kind: EntryKind,
    /// The issue's title: the step and the tester's first words.
    pub title: String,
    /// What the tester said, as they said it. Empty for a snag marked with
    /// no words.
    #[serde(default)]
    pub words: String,
    /// When it's done: the step's "you should see", unless edited.
    #[serde(default)]
    pub done_when: String,
    /// The log entries it's from, oldest first.
    pub marks: Vec<GuidedMark>,
    /// A clip of the recording around its first mark, with a still: the
    /// first of [`GuidedCard::clips_of`] it, as control last set it. Read
    /// the card's `clips` for all of a merged row's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub clip: Option<GuidedClip>,
    /// Once filed: the issue it became, or why it wasn't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub filed: Option<GuidedFiled>,
}

/// One log entry a row is from, and where it is in the recording.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedMark {
    /// The entry's `seq`.
    pub seq: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub step: Option<String>,
    /// When, in ms since the epoch.
    pub at: u64,
    /// How far in, in ms: into the recording when `in_recording`, else
    /// into the guided session.
    pub offset_ms: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub in_recording: bool,
    /// Who said it (Arugula #2258): the entry's speaker on the call when
    /// it has one, else who made the move ([`GuidedEntry::said_by`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub by: Option<GuidedBy>,
}

/// A clip of the recording around a snag or a note (Arugula #2244), made
/// on the machine that holds the recording.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedClip {
    /// The machine holding it, by id.
    pub machine: String,
    /// Its span in the recording, in ms from its start.
    pub from_ms: u64,
    pub to_ms: u64,
    /// Where the clip is, once made: its chat file's link on control
    /// (`/api/chat/rooms/…/files/…`, for the card's readers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub video: Option<String>,
    /// A still frame at the entry's time, as `video`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub still: Option<String>,
    /// The log entry it's around, by its `seq`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub seq: Option<u64>,
    /// The entry's time in the recording, in ms: where the still is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub at_ms: Option<u64>,
}

/// What filing a row did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedFiled {
    /// The native issue it became, `iss_…`, and its number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub issue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub number: Option<u64>,
    /// Why it wasn't filed, or wasn't put on the board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub error: Option<String>,
}

/// Approve's answer to a guided session's card: which rows, as edited, and
/// where.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedFile {
    /// The board, `brd_…`. Default: the card's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub board: Option<String>,
    /// The rows to file, in order; a row left out isn't filed. None: every
    /// row, as proposed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub rows: Option<Vec<GuidedRowEdit>>,
}

/// One row to file, by its id, with what the person changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedRowEdit {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub words: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub done_when: Option<String>,
    /// Other rows folded into this one (their marks join its own; their
    /// words are the person's to add): they aren't filed on their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<String>>"))]
    pub merged: Vec<String>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// The card for `s`, an ended guided session with all its log: its
/// summary and one row per snag or note. Its places (`board`, `boards`,
/// `issue`) are control's to fill.
pub fn card(s: &GuidedSession) -> GuidedCard {
    let ended_at = s.ended_at.unwrap_or_else(|| s.log.last().map_or(s.started_at, |e| e.at));
    let spent = spent(s, ended_at);
    let mut summary = GuidedSummary { took_ms: ended_at.saturating_sub(s.started_at), ..Default::default() };
    for st in &s.steps {
        match st.state {
            StepState::Passed => summary.passed += 1,
            StepState::Snagged => summary.snagged += 1,
            StepState::Skipped => summary.skipped += 1,
            StepState::Open => summary.not_run += 1,
        }
        summary.steps.push(GuidedStepTime {
            id: st.id.clone(),
            title: st.title.clone(),
            state: st.state,
            spent_ms: spent.get(st.id.as_str()).copied().unwrap_or(0),
            budget_ms: st.budget.map(|b| b * 1000),
        });
    }
    if s.steps.iter().any(|st| st.budget.is_some()) {
        summary.budget_ms = Some(s.steps.iter().filter_map(|st| st.budget).sum::<u64>() * 1000);
    }
    let found: Vec<_> = found(s).collect();
    let rows = found
        .iter()
        .take(ROWS_MAX)
        .enumerate()
        .map(|(i, e)| {
            let step = e.step.as_deref().and_then(|id| s.step(id));
            let words = e.text.trim().to_owned();
            GuidedRow {
                id: format!("r{}", i + 1),
                kind: e.kind,
                title: title_of(step, &words, e.kind),
                done_when: done_when_of(step),
                words,
                marks: vec![mark_of(s, e)],
                ..Default::default()
            }
        })
        .collect();
    GuidedCard {
        session: s.id.clone(),
        room: s.room.clone(),
        title: s.title.clone(),
        started_at: s.started_at,
        ended_at,
        summary,
        rows,
        more: found.len().saturating_sub(ROWS_MAX) as u32,
        recording: s.recording.is_some(),
        ..Default::default()
    }
}

/// The log entries a card proposes rows for: its snags and notes.
fn found(s: &GuidedSession) -> impl Iterator<Item = &GuidedEntry> {
    s.log.iter().filter(|e| matches!(e.kind, EntryKind::Snagged | EntryKind::Note))
}

/// The clips a recording of `s` has (Arugula #2244): one around each snag
/// and note its card proposes a row for, with the recording starting at
/// `recording_at` (ms since the epoch) and `length_ms` long, when that's
/// known. Each runs from [`CLIP_BEFORE_MS`] before its entry to
/// [`CLIP_AFTER_MS`] after, inside the recording; an entry from before the
/// recording started, or after it ended, has none. Their `video` and
/// `still` are for the machine to fill.
pub fn clip_spans(s: &GuidedSession, recording_at: u64, length_ms: Option<u64>) -> Vec<GuidedClip> {
    let Some(rec) = &s.recording else { return vec![] };
    found(s)
        .take(ROWS_MAX)
        .filter_map(|e| {
            let at_ms = e.at.checked_sub(recording_at)?;
            let (from_ms, to_ms) = clip_span(at_ms, length_ms)?;
            Some(GuidedClip {
                machine: rec.machine.clone(),
                from_ms,
                to_ms,
                seq: Some(e.seq),
                at_ms: Some(at_ms),
                ..Default::default()
            })
        })
        .collect()
}

/// The span of a clip around `at_ms` into a recording `length_ms` long
/// (when known), in ms: [`CLIP_BEFORE_MS`] before it to [`CLIP_AFTER_MS`]
/// after, inside the recording. None past its end.
pub fn clip_span(at_ms: u64, length_ms: Option<u64>) -> Option<(u64, u64)> {
    if length_ms.is_some_and(|len| at_ms >= len) {
        return None;
    }
    let to = at_ms + CLIP_AFTER_MS;
    Some((at_ms.saturating_sub(CLIP_BEFORE_MS), length_ms.map_or(to, |len| to.min(len))))
}

/// What the recording's machine is to clip for `s`, an ended guided
/// session with all its log, and `card`, its card as it is now
/// ([`crate::guided::agent_room_guided_clips`]). None when nothing was
/// recorded.
pub fn clips_wanted(s: &GuidedSession, card: Option<&GuidedCard>) -> Option<crate::guided::GuidedClipsWanted> {
    let recording = s.recording.clone()?;
    Some(crate::guided::GuidedClipsWanted {
        title: s.title.clone(),
        started_at: s.started_at,
        ended_at: s.ended_at.unwrap_or_else(|| s.log.last().map_or(s.started_at, |e| e.at)),
        recording,
        entries: found(s).take(ROWS_MAX).map(|e| crate::guided::GuidedClipAt { seq: e.seq, at: e.at }).collect(),
        done: card
            .map(|c| c.clips.iter().filter(|c| c.video.is_some()).filter_map(|c| c.seq).collect())
            .unwrap_or_default(),
        noted: card.is_some_and(|c| c.clips_note.is_some()),
    })
}

/// How long each step was the current one, in ms, read from the log's
/// `started`, `moved` and `ended` entries.
fn spent(s: &GuidedSession, ended_at: u64) -> BTreeMap<String, u64> {
    let mut out: BTreeMap<String, u64> = BTreeMap::new();
    let mut add = |step: Option<&str>, from: u64, to: u64| {
        if let Some(step) = step.filter(|id| s.step(id).is_some()) {
            *out.entry(step.to_owned()).or_default() += to.saturating_sub(from);
        }
    };
    let mut cur: Option<&str> = None;
    let mut since = s.started_at;
    let mut ended = false;
    for e in &s.log {
        match e.kind {
            EntryKind::Started => {
                cur = e.step.as_deref();
                since = e.at;
            }
            EntryKind::Moved => {
                add(cur, since, e.at);
                cur = e.step.as_deref();
                since = e.at;
            }
            EntryKind::Ended => {
                add(cur, since, e.at);
                ended = true;
                break;
            }
            _ => {}
        }
    }
    if !ended {
        add(cur, since, ended_at);
    }
    out
}

fn mark_of(s: &GuidedSession, e: &GuidedEntry) -> GuidedMark {
    let (offset_ms, in_recording) = match &s.recording {
        Some(r) if e.at >= r.at => (e.at - r.at, true),
        _ => (e.at.saturating_sub(s.started_at), false),
    };
    GuidedMark { seq: e.seq, step: e.step.clone(), at: e.at, offset_ms, in_recording, by: Some(e.said_by().clone()) }
}

/// A row's title: its step's id and the tester's first words, or the
/// step's title when they said none.
fn title_of(step: Option<&GuidedStep>, words: &str, kind: EntryKind) -> String {
    let first = words.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let said = if first.is_empty() {
        match (step, kind) {
            (Some(st), EntryKind::Snagged) => format!("{} snagged", plain(&st.title)),
            (Some(st), _) => plain(&st.title),
            (None, _) => "A note from a guided session".to_owned(),
        }
    } else {
        shorten(first, TITLE_WORDS)
    };
    let title = match step {
        Some(st) => format!("{}: {said}", st.id),
        None => said,
    };
    cut(&title, ROW_TITLE_MAX)
}

/// `s` cut at a word to at most `max` characters, ending in "…" when cut.
fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let head = cut(s, max);
    let head = match head.rfind(char::is_whitespace) {
        Some(i) if i > max / 2 => &head[..i],
        _ => head.as_str(),
    };
    format!("{}…", head.trim_end_matches([',', ';', ':', '.', ' ']))
}

/// A row's "Done when": its step's "you should see", else that the step
/// runs as the script says.
fn done_when_of(step: Option<&GuidedStep>) -> String {
    match step {
        Some(st) if !st.see.trim().is_empty() => st.see.trim().to_owned(),
        Some(st) => format!("Step {} runs as the script says, with no snag.", st.id),
        None => String::new(),
    }
}

/// `ms` as a clock: `3:07`, or `1:02:07` past an hour.
pub fn clock(ms: u64) -> String {
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

impl GuidedCard {
    /// The rows Approve files with `answer`: each kept one in its order,
    /// with its edits, and the marks of rows merged into it. Refused, with
    /// what to say, for a row that isn't the card's, one kept twice, or an
    /// edit past its length.
    pub fn filing(&self, answer: Option<&GuidedFile>) -> Result<Vec<GuidedRow>, String> {
        let Some(edits) = answer.and_then(|a| a.rows.as_ref()) else {
            return Ok(self.rows.clone());
        };
        let row = |id: &str| self.rows.iter().find(|r| r.id == id).ok_or_else(|| format!("the card has no row {id}"));
        let mut used = HashSet::new();
        let mut out = vec![];
        for e in edits {
            let mut r = row(&e.id)?.clone();
            for id in std::iter::once(&e.id).chain(&e.merged) {
                if !used.insert(id.as_str()) {
                    return Err(format!("row {id} is filed twice"));
                }
            }
            for id in &e.merged {
                r.marks.extend(row(id)?.marks.iter().cloned());
            }
            r.marks.sort_by_key(|m| m.seq);
            r.marks.dedup_by_key(|m| m.seq);
            if let Some(t) = &e.title {
                let t = t.trim();
                if t.is_empty() {
                    return Err(format!("row {} needs a title", e.id));
                }
                r.title = edited(t, ROW_TITLE_MAX, "title")?;
            }
            if let Some(w) = &e.words {
                r.words = edited(w.trim(), ROW_TEXT_MAX, "words")?;
            }
            if let Some(d) = &e.done_when {
                r.done_when = edited(d.trim(), ROW_TEXT_MAX, "\"Done when\"")?;
            }
            out.push(r);
        }
        Ok(out)
    }

    /// The body of the issue `row` becomes: the tester's words, each of
    /// its steps with what you should see and what counts as a snag, when
    /// it was said, and its "Done when". Markdown.
    pub fn issue_body(&self, row: &GuidedRow, steps: &[GuidedStep]) -> String {
        let mut out = String::new();
        if !row.words.is_empty() {
            out.push_str(&quoted(&row.words));
            out.push_str("\n\n");
        }
        let found = match &self.issue {
            Some(GuidedPlace { number: Some(n), .. }) => format!(" (#{n})"),
            _ => String::new(),
        };
        out.push_str(&format!("From the guided session **{}**{found}.\n", one_line(&self.title)));
        let mut seen = HashSet::new();
        for m in &row.marks {
            let Some(id) = m.step.as_deref() else { continue };
            if !seen.insert(id) {
                continue;
            }
            let Some(st) = steps.iter().find(|s| s.id == id) else { continue };
            out.push_str(&format!("\n**Step {}: {}**\n", st.id, one_line(&st.title)));
            if !st.see.trim().is_empty() {
                out.push_str(&format!("- You should see: {}\n", one_line(&st.see)));
            }
            if !st.snag_if.trim().is_empty() {
                out.push_str(&format!("- Snag if: {}\n", one_line(&st.snag_if)));
            }
        }
        out.push_str(&format!("\n{}\n", times(&row.marks)));
        match self.clips_of(row).len() {
            0 => {}
            1 => out.push_str("The recording's clip of it is in this issue's thread.\n"),
            _ => out.push_str("The recording's clips of it are in this issue's thread.\n"),
        }
        if !row.done_when.is_empty() {
            out.push_str(&format!("\n**Done when:** {}\n", row.done_when));
        }
        out
    }

    /// `row`'s clips: those of its marks, in their order.
    pub fn clips_of(&self, row: &GuidedRow) -> Vec<&GuidedClip> {
        row.marks.iter().filter_map(|m| self.clips.iter().find(|c| c.seq == Some(m.seq))).collect()
    }

    /// Keep `clip`, in place of the one for the same entry, and as the
    /// `clip` of each row whose first mark it's around.
    pub fn set_clip(&mut self, clip: GuidedClip) {
        match self.clips.iter_mut().find(|c| c.seq == clip.seq) {
            Some(c) => *c = clip.clone(),
            None => {
                self.clips.push(clip.clone());
                self.clips.sort_by_key(|c| c.seq);
            }
        }
        for r in &mut self.rows {
            if r.marks.first().map(|m| m.seq) == clip.seq {
                r.clip = Some(clip.clone());
            }
        }
    }

    /// Put the rows' times right for a recording that really started at
    /// `recording_at` (ms since the epoch), as its file says: each mark from
    /// then on is at its time in the recording, and one from before at its
    /// time in the guided session.
    pub fn retime(&mut self, recording_at: u64) {
        self.recording = true;
        let started_at = self.started_at;
        for m in self.rows.iter_mut().flat_map(|r| r.marks.iter_mut()) {
            (m.offset_ms, m.in_recording) = match m.at.checked_sub(recording_at) {
                Some(o) => (o, true),
                None => (m.at.saturating_sub(started_at), false),
            };
        }
    }

    /// What's posted with one of a filed row's clips in its issue's
    /// thread: "The recording from 2:52 to 3:22, around step a2 at 3:12."
    pub fn clip_comment(&self, row: &GuidedRow, clip: &GuidedClip) -> String {
        let step = row
            .marks
            .iter()
            .find(|m| Some(m.seq) == clip.seq)
            .and_then(|m| m.step.as_deref())
            .map(|s| format!("step {s} "))
            .unwrap_or_default();
        let at = clip.at_ms.map(|a| format!(", around {step}at {}", clock(a))).unwrap_or_default();
        format!(
            "The recording of **{}** from {} to {}{at}.",
            one_line(&self.title),
            clock(clip.from_ms),
            clock(clip.to_ms)
        )
    }

    /// What's posted on the findings issue once the card is answered:
    /// the tally, each step's time against its budget, what was filed (or
    /// that nothing was) and the steps the next run starts on. Markdown.
    pub fn summary_markdown(&self, filed: &[GuidedRow]) -> String {
        let s = &self.summary;
        let mut out = format!(
            "**Guided session: {}**, {}{}\n\n{}\n",
            one_line(&self.title),
            clock(s.took_ms),
            s.budget_ms.map(|b| format!(" (budget {})", clock(b))).unwrap_or_default(),
            tally(s),
        );
        if !s.steps.is_empty() {
            out.push_str("\n| Step | | Took | Budget |\n|---|---|---|---|\n");
            for st in &s.steps {
                let budget = st.budget_ms.map(clock).unwrap_or_default();
                let took = if st.over() { format!("**{}** (over)", clock(st.spent_ms)) } else { clock(st.spent_ms) };
                let word = state_word(st.state);
                out.push_str(&format!(
                    "| {} {} | {word} | {took} | {budget} |\n",
                    st.id,
                    one_line(&st.title).replace('|', "\\|")
                ));
            }
        }
        let made: Vec<_> = filed.iter().filter(|r| r.filed.as_ref().is_some_and(|f| f.number.is_some())).collect();
        let board = self.filed_on.as_ref().or(self.board.as_ref()).map(|b| b.title.as_str()).unwrap_or("its board");
        if made.is_empty() {
            out.push_str("\nNo rows filed.\n");
        } else {
            out.push_str(&format!("\nFiled on **{}**:\n", one_line(board)));
            for r in &made {
                let n = r.filed.as_ref().and_then(|f| f.number).unwrap_or_default();
                out.push_str(&format!("- #{n} {} ({})\n", one_line(&r.title), when(&r.marks)));
            }
        }
        let failed = filed.iter().filter(|r| r.filed.as_ref().is_some_and(|f| f.error.is_some())).count();
        if failed > 0 {
            out.push_str(&format!("\n{failed} of {} rows weren't filed: the card says why.\n", filed.len()));
        }
        let left: Vec<_> = s.left().map(|st| st.id.as_str()).collect();
        if !left.is_empty() {
            out.push_str(&format!("\nStill to run, where the next run starts: {}.\n", left.join(", ")));
        }
        out
    }
}

/// "3 passed · 2 snags · 1 skipped · 4 to run", leaving out what's 0: as
/// the page's guided session pane says it.
pub fn tally(s: &GuidedSummary) -> String {
    let snags = if s.snagged == 1 { "snag" } else { "snags" };
    let parts: Vec<String> = [(s.passed, "passed"), (s.snagged, snags), (s.skipped, "skipped"), (s.not_run, "to run")]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, w)| format!("{n} {w}"))
        .collect();
    if parts.is_empty() { "No steps".to_owned() } else { parts.join(" · ") }
}

/// A step's state as the summary's table says it, as the pane does.
fn state_word(state: StepState) -> &'static str {
    match state {
        StepState::Open => "to run",
        StepState::Snagged => "snag",
        s => s.word(),
    }
}

/// "Said by Ann at 3:12 in the recording.", "Said by Ann at 3:12, Bo at
/// 7:40 into the guided session.", or "At 3:12 in the recording." when
/// no mark names who said it.
fn times(marks: &[GuidedMark]) -> String {
    if marks.is_empty() {
        return String::new();
    }
    let name = |m: &GuidedMark| m.by.as_ref().map(|b| one_line(&b.name)).unwrap_or_default();
    if marks.iter().all(|m| name(m).is_empty()) {
        return format!("At {}.", when(marks));
    }
    // Each run of marks by the same person: "Ann at 3:12 and 7:40".
    let mut runs: Vec<(String, Vec<String>)> = vec![];
    for m in marks {
        let who = name(m);
        match runs.last_mut() {
            Some((w, clocks)) if *w == who => clocks.push(clock(m.offset_ms)),
            _ => runs.push((who, vec![clock(m.offset_ms)])),
        }
    }
    let said: Vec<String> = runs
        .iter()
        .map(|(who, clocks)| format!("{} at {}", if who.is_empty() { "someone" } else { who }, listed(clocks)))
        .collect();
    format!("Said by {} {}.", said.join(", "), within(marks))
}

/// "3:12 in the recording", or "3:12 and 7:40 into the guided session".
fn when(marks: &[GuidedMark]) -> String {
    if marks.is_empty() {
        return String::new();
    }
    let clocks: Vec<String> = marks.iter().map(|m| clock(m.offset_ms)).collect();
    format!("{} {}", listed(&clocks), within(marks))
}

/// "3:12", "3:12 and 7:40", "1:02, 3:12 and 7:40".
fn listed(clocks: &[String]) -> String {
    match clocks {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Where `marks`' times are from.
fn within(marks: &[GuidedMark]) -> &'static str {
    if marks.iter().all(|m| m.in_recording) { "in the recording" } else { "into the guided session" }
}

fn edited(s: &str, max: usize, what: &str) -> Result<String, String> {
    if s.chars().count() > max {
        return Err(format!("a row's {what} is at most {max} characters"));
    }
    Ok(s.to_owned())
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn quoted(s: &str) -> String {
    s.lines()
        .map(|l| if l.trim().is_empty() { ">".to_owned() } else { format!("> {l}") })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guided::{GuidedBy, GuidedEntry, GuidedRecording};

    fn step(id: &str, budget: Option<u64>) -> GuidedStep {
        GuidedStep {
            id: id.into(),
            title: format!("Do {id}"),
            see: format!("You see {id}."),
            snag_if: format!("{id} breaks."),
            budget,
            ..Default::default()
        }
    }

    fn entry(seq: u64, at: u64, step: &str, kind: EntryKind, text: &str) -> GuidedEntry {
        GuidedEntry { seq, at, step: Some(step.into()), kind, text: text.into(), ..Default::default() }
    }

    /// Three steps, three snags and a note: a1 passed in 40 s, a2 snagged
    /// twice over 3 min (budget 2 min), a3 skipped, a4 never run.
    fn session() -> GuidedSession {
        let t = 1_000_000;
        let mut steps = vec![step("a1", Some(60)), step("a2", Some(120)), step("a3", None), step("a4", None)];
        steps[0].state = StepState::Passed;
        steps[1].state = StepState::Snagged;
        steps[2].state = StepState::Skipped;
        GuidedSession {
            id: "gds_1".into(),
            room: "ob_1".into(),
            title: "macOS rehearsal".into(),
            steps,
            started_at: t,
            ended_at: Some(t + 300_000),
            recording: Some(GuidedRecording { machine: "m1".into(), at: t + 10_000, path: None }),
            log: vec![
                entry(1, t, "a1", EntryKind::Started, ""),
                entry(2, t + 40_000, "a1", EntryKind::Passed, ""),
                entry(3, t + 40_000, "a2", EntryKind::Moved, ""),
                entry(4, t + 100_000, "a2", EntryKind::Snagged, "It asked for a password.\nTwice, actually."),
                entry(5, t + 130_000, "a2", EntryKind::Note, "the dialog is too small"),
                entry(6, t + 200_000, "a2", EntryKind::Snagged, ""),
                entry(7, t + 220_000, "a3", EntryKind::Moved, ""),
                entry(8, t + 225_000, "a3", EntryKind::Skipped, ""),
                entry(9, t + 230_000, "a4", EntryKind::Moved, ""),
                entry(10, t + 240_000, "a4", EntryKind::Question, "what now?"),
                entry(11, t + 300_000, "a4", EntryKind::Ended, ""),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn a_card_sums_the_steps_and_proposes_a_row_per_snag_or_note() {
        let c = card(&session());
        let s = &c.summary;
        assert_eq!((s.passed, s.snagged, s.skipped, s.not_run), (1, 1, 1, 1));
        assert_eq!(s.took_ms, 300_000);
        assert_eq!(s.budget_ms, Some(180_000));
        let spent: Vec<_> = s.steps.iter().map(|st| (st.id.as_str(), st.spent_ms, st.over())).collect();
        assert_eq!(spent, [("a1", 40_000, false), ("a2", 180_000, true), ("a3", 10_000, false), ("a4", 70_000, false)]);
        assert_eq!(s.left().map(|st| st.id.as_str()).collect::<Vec<_>>(), ["a3", "a4"]);
        assert!(c.recording);

        let rows: Vec<_> = c.rows.iter().map(|r| (r.id.as_str(), r.kind, r.title.as_str())).collect();
        assert_eq!(
            rows,
            [
                ("r1", EntryKind::Snagged, "a2: It asked for a password."),
                ("r2", EntryKind::Note, "a2: the dialog is too small"),
                ("r3", EntryKind::Snagged, "a2: Do a2 snagged"),
            ]
        );
        assert_eq!(c.rows[0].words, "It asked for a password.\nTwice, actually.");
        assert_eq!(c.rows[0].done_when, "You see a2.");
        // In the recording, which started 10 s in.
        assert_eq!(c.rows[0].marks[0].offset_ms, 90_000);
        assert!(c.rows[0].marks[0].in_recording);
    }

    #[test]
    fn a_long_first_line_is_cut_at_a_word() {
        let words =
            "this is a very long snag that goes on and on about how the window opened in the wrong place entirely";
        let t = title_of(None, words, EntryKind::Note);
        assert!(t.ends_with('…'), "{t}");
        assert!(t.chars().count() <= TITLE_WORDS + 1, "{t}");
        assert!(words.starts_with(t.trim_end_matches('…')), "{t}");
    }

    #[test]
    fn filing_keeps_edits_and_merges_and_refuses_strangers() {
        let c = card(&session());
        assert_eq!(c.filing(None).unwrap().len(), 3);
        let answer = GuidedFile {
            board: None,
            rows: Some(vec![GuidedRowEdit {
                id: "r3".into(),
                title: Some("a2: the password prompt".into()),
                merged: vec!["r1".into()],
                ..Default::default()
            }]),
        };
        let rows = c.filing(Some(&answer)).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "a2: the password prompt");
        assert_eq!(rows[0].marks.iter().map(|m| m.seq).collect::<Vec<_>>(), [4, 6]);

        let twice = GuidedFile {
            board: None,
            rows: Some(vec![
                GuidedRowEdit { id: "r1".into(), ..Default::default() },
                GuidedRowEdit { id: "r2".into(), merged: vec!["r1".into()], ..Default::default() },
            ]),
        };
        assert_eq!(c.filing(Some(&twice)).unwrap_err(), "row r1 is filed twice");
        let stranger =
            GuidedFile { board: None, rows: Some(vec![GuidedRowEdit { id: "r9".into(), ..Default::default() }]) };
        assert_eq!(c.filing(Some(&stranger)).unwrap_err(), "the card has no row r9");
    }

    #[test]
    fn an_issue_body_has_the_words_the_step_the_time_and_done_when() {
        let s = session();
        let mut c = card(&s);
        c.issue = Some(GuidedPlace { id: "iss_1".into(), title: "Rehearsal".into(), number: Some(2071) });
        let mut row = c.rows[0].clone();
        row.marks.extend(c.rows[2].marks.clone());
        let body = c.issue_body(&row, &s.steps);
        assert_eq!(
            body,
            "> It asked for a password.\n> Twice, actually.\n\n\
             From the guided session **macOS rehearsal** (#2071).\n\n\
             **Step a2: Do a2**\n- You should see: You see a2.\n- Snag if: a2 breaks.\n\n\
             At 1:30 and 3:10 in the recording.\n\n\
             **Done when:** You see a2.\n"
        );
    }

    /// Each mark says who said it (Arugula #2258): the speaker on the
    /// call, else who made the move; the issue's body names them.
    #[test]
    fn a_row_says_who_said_it() {
        let person =
            |kind: &str, id: &str, name: &str| GuidedBy { kind: kind.into(), id: id.into(), name: name.into() };
        let talker = person("character", "chr_1", "Chief of staff");
        let mut s = session();
        for e in &mut s.log {
            e.by = talker.clone();
        }
        s.log[3].speaker = Some(person("account", "acc_a", "Ann"));
        s.log[4].speaker = Some(person("guest", "g_1", "Bo"));
        let c = card(&s);
        let who: Vec<_> = c.rows.iter().map(|r| r.marks[0].by.as_ref().map(|b| b.name.as_str())).collect();
        assert_eq!(who, [Some("Ann"), Some("Bo"), Some("Chief of staff")], "the speaker, else by");

        let mut row = c.rows[0].clone();
        row.marks.extend(c.rows[2].marks.clone());
        assert!(
            c.issue_body(&row, &s.steps).contains("\nSaid by Ann at 1:30, Chief of staff at 3:10 in the recording.\n")
        );
        let mut both = c.rows[0].clone();
        both.marks.push(GuidedMark { seq: 9, offset_ms: 200_000, ..both.marks[0].clone() });
        assert!(c.issue_body(&both, &s.steps).contains("\nSaid by Ann at 1:30 and 3:20 in the recording.\n"));
    }

    #[test]
    fn the_summary_lists_each_step_what_was_filed_and_what_is_left() {
        let mut c = card(&session());
        c.board = Some(GuidedPlace { id: "brd_1".into(), title: "Onboarding".into(), number: None });
        let mut rows = c.filing(None).unwrap();
        rows[0].filed = Some(GuidedFiled { issue: Some("iss_9".into()), number: Some(2301), error: None });
        rows[1].filed = Some(GuidedFiled { error: Some("no".into()), ..Default::default() });
        let md = c.summary_markdown(&rows[..2]);
        assert!(
            md.starts_with(
                "**Guided session: macOS rehearsal**, 5:00 (budget 3:00)\n\n1 passed · 1 snag · 1 skipped · 1 to run\n"
            ),
            "{md}"
        );
        assert!(md.contains("| a2 Do a2 | snag | **3:00** (over) | 2:00 |"), "{md}");
        assert!(md.contains("| a4 Do a4 | to run | 1:10 |  |"), "{md}");
        assert!(
            md.contains("Filed on **Onboarding**:\n- #2301 a2: It asked for a password. (1:30 in the recording)\n"),
            "{md}"
        );
        assert!(md.contains("1 of 2 rows weren't filed"), "{md}");
        assert!(md.ends_with("Still to run, where the next run starts: a3, a4.\n"), "{md}");
        assert!(c.summary_markdown(&[]).contains("No rows filed."));
    }

    /// A clip around each snag and note, 20 s before to 10 s after, kept
    /// inside the recording: none for an entry past its end.
    #[test]
    fn a_clip_spans_each_snag_and_note_inside_the_recording() {
        let s = session();
        let rec = s.recording.as_ref().unwrap().at;
        let spans: Vec<_> =
            clip_spans(&s, rec, None).iter().map(|c| (c.seq.unwrap(), c.from_ms, c.at_ms.unwrap(), c.to_ms)).collect();
        assert_eq!(
            spans,
            [(4, 70_000, 90_000, 100_000), (5, 100_000, 120_000, 130_000), (6, 170_000, 190_000, 200_000)]
        );
        assert!(clip_spans(&s, rec, None).iter().all(|c| c.machine == "m1" && c.video.is_none()));
        // A recording that started 5 s into the first snag's lead-up and
        // ends 2:05 in: the first is cut short at the start, the second at
        // the end, the third is past it.
        let spans: Vec<_> =
            clip_spans(&s, rec + 75_000, Some(50_000)).iter().map(|c| (c.seq.unwrap(), c.from_ms, c.to_ms)).collect();
        assert_eq!(spans, [(4, 0, 25_000), (5, 25_000, 50_000)]);
        // One that started after them all has none, and no recording none.
        assert!(clip_spans(&s, rec + 250_000, None).is_empty());
        assert!(clip_spans(&GuidedSession { recording: None, ..s }, rec, None).is_empty());
    }

    /// Clips are kept by entry: an edited row keeps its own, a merged row
    /// has its marks' clips, the issue body says where they are, and the
    /// thread's line names the span and the step.
    #[test]
    fn a_rows_clips_follow_its_marks() {
        let s = session();
        let mut c = card(&s);
        let rec = s.recording.as_ref().unwrap().at;
        for mut clip in clip_spans(&s, rec, None) {
            clip.video = Some(format!("/api/chat/rooms/st_1/files/cf_v{}", clip.seq.unwrap()));
            c.set_clip(clip);
        }
        assert_eq!(c.clips.len(), 3);
        assert_eq!(c.rows[0].clip.as_ref().and_then(|c| c.seq), Some(4));
        // Sent again, it's kept once.
        let again = c.clips[0].clone();
        c.set_clip(again);
        assert_eq!(c.clips.len(), 3);

        let answer = GuidedFile {
            board: None,
            rows: Some(vec![GuidedRowEdit {
                id: "r3".into(),
                title: Some("a2: the password prompt".into()),
                merged: vec!["r1".into()],
                ..Default::default()
            }]),
        };
        let rows = c.filing(Some(&answer)).unwrap();
        let seqs: Vec<_> = c.clips_of(&rows[0]).iter().map(|c| c.seq.unwrap()).collect();
        assert_eq!(seqs, [4, 6]);
        let body = c.issue_body(&rows[0], &s.steps);
        assert!(body.contains("The recording's clips of it are in this issue's thread.\n"), "{body}");
        let body = c.issue_body(&c.rows[1], &s.steps);
        assert!(body.contains("The recording's clip of it is in this issue's thread.\n"), "{body}");
        let mut bare = card(&s);
        bare.clips.clear();
        assert!(!bare.issue_body(&bare.rows[0], &s.steps).contains("thread"));

        assert_eq!(
            c.clip_comment(&rows[0], c.clips_of(&rows[0])[1]),
            "The recording of **macOS rehearsal** from 2:50 to 3:20, around step a2 at 3:10."
        );
    }

    /// What the machine is asked to clip: each snag and note with its time,
    /// and what control has already.
    #[test]
    fn what_the_machine_clips() {
        let s = session();
        let mut c = card(&s);
        let w = clips_wanted(&s, Some(&c)).unwrap();
        assert_eq!(
            w.entries.iter().map(|e| (e.seq, e.at - s.started_at)).collect::<Vec<_>>(),
            [(4, 100_000), (5, 130_000), (6, 200_000)]
        );
        assert!(w.done.is_empty() && !w.noted);
        assert_eq!((w.recording.machine.as_str(), w.ended_at), ("m1", s.started_at + 300_000));
        let mut clip = clip_spans(&s, w.recording.at, None).remove(1);
        clip.video = Some("/v".into());
        c.set_clip(clip);
        c.clips_note = Some("no".into());
        let w = clips_wanted(&s, Some(&c)).unwrap();
        assert_eq!((w.done, w.noted), (vec![5], true));
        assert!(clips_wanted(&GuidedSession { recording: None, ..s }, None).is_none());
        assert_eq!(clip_span(5_000, Some(12_000)), Some((0, 12_000)));
        assert_eq!(clip_span(12_000, Some(12_000)), None);
    }

    /// The recording's own start, from its file, puts the rows' times right.
    #[test]
    fn retime_puts_the_rows_in_the_recordings_time() {
        let s = session();
        let mut c = card(&s);
        let t = s.started_at;
        c.retime(t + 110_000);
        let marks: Vec<_> = c.rows.iter().map(|r| (r.marks[0].offset_ms, r.marks[0].in_recording)).collect();
        assert_eq!(marks, [(100_000, false), (20_000, true), (90_000, true)]);
    }

    #[test]
    fn clocks() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(187_000), "3:07");
        assert_eq!(clock(3_727_000), "1:02:07");
    }
}
