//! A guided session on a call (Arugula #2240, the Guided sessions Doc's
//! ticket 1): a script someone runs through out loud, such as a
//! user-acceptance checklist or an interview guide, with its steps, a
//! clock, each step's state and a log of what was said, kept by control so
//! a restart of the talker's machine loses none of it. Always "guided
//! session": a session alone is a group of tabs (docs/data-model.md).
//!
//! - **Where it lives.** On a room's call: a room has at most one running
//!   ([`GuidedSession::ended_at`] none) at a time. A call has no id of its
//!   own (it's the room's current call), so the room is the key.
//! - **The script.** A project Doc's section, parsed into steps by
//!   [`parse_steps`] when the guided session starts and copied in, so
//!   editing the Doc doesn't move one that's running. Or steps given
//!   outright ([`GuidedStart::steps`]).
//! - **The clock** starts with it, [`GuidedSession::started_at`]. A log
//!   entry's time on the call is its `at` less that, or less
//!   [`GuidedRecording::at`] for its time in the recording.
//! - **Each step's state:** open, passed, snagged or skipped
//!   ([`StepState`]); one step is current.
//! - **The log:** notes, snags, questions and answers, each with its time
//!   and its step ([`GuidedEntry`]), oldest first, never rewritten.
//!   Time spent on each step is read from its `moved` entries.
//! - **Its recording** ([`GuidedRecording`], Arugula #2244): the screen
//!   recorded on one of the person's machines, marked by them on the page
//!   ([`chat_room_guided_record`]) or by an agent on that machine. Once it
//!   ends, that machine cuts a clip and a still around each snag and note
//!   ([`agent_room_guided_clips`]) for the card
//!   ([`crate::guided_card::GuidedCard::clips`]).
//! - **Who runs it** ([`GuidedRunner`]: the chief of staff, or a board's
//!   lead) and **where findings go** ([`GuidedFindings`]: an issue and a
//!   board).
//!
//! It's read and moved by people on the page ([`chat_room_guided`]) and
//! by agents ([`agent_room_guided`]): a machine's agent with `threads.post`
//! over the room, or a talker on the room's call, with its call's
//! credential. Every change is [`crate::chat::ChatLive::Guided`] to the
//! room's readers.

use serde::{Deserialize, Serialize};

/// `GET`: the room's guided session, the running one, else the last that
/// ran ([`GuidedSession`]; 404 when it never had one). `POST` a
/// [`GuidedStart`]: start one, answered the [`GuidedSession`] (409
/// [`RUNNING`] while one is running: `GET` it). A reader of the room reads it; one who may
/// post there starts it, and must read the Doc it's from.
pub fn chat_room_guided(room: &str) -> String {
    format!("/api/chat/rooms/{room}/guided")
}

/// `GET` one of the room's guided sessions by its id (`gds_…`), with
/// [`GuidedQuery`].
pub fn chat_room_guided_one(room: &str, id: &str) -> String {
    format!("/api/chat/rooms/{room}/guided/{id}")
}

/// `POST` a [`GuidedMove`]: move a guided session on, answered
/// [`GuidedMoved`]. Whoever may post in the room; a guided session that
/// ended takes no move (409).
pub fn chat_room_guided_moves(room: &str, id: &str) -> String {
    format!("/api/chat/rooms/{room}/guided/{id}/moves")
}

/// [`chat_room_guided`] for a machine's agent, signed by the machine: with
/// its `threads.read` power over the room to read, `threads.post` to start.
/// A talker's credential (a character on the room's call) reads, and
/// starts none.
pub fn agent_room_guided(room: &str) -> String {
    format!("/api/daemon/chat/rooms/{room}/guided")
}

/// [`chat_room_guided_one`] for a machine's agent, as [`agent_room_guided`].
pub fn agent_room_guided_one(room: &str, id: &str) -> String {
    format!("/api/daemon/chat/rooms/{room}/guided/{id}")
}

/// [`chat_room_guided_moves`] for a machine's agent: with its
/// `threads.post` power over the room, or a talker's credential for a
/// character on the room's call.
pub fn agent_room_guided_moves(room: &str, id: &str) -> String {
    format!("/api/daemon/chat/rooms/{room}/guided/{id}/moves")
}

/// `GET`: the person's machines that can record a guided session's screen
/// now, [`GuidedRecorders`]: their own, on control's relay, that cut clips
/// (`guided.record`).
///
/// `POST` a [`GuidedRecordStart`]: say the screen is being recorded for
/// the guided session on one of the person's machines (Arugula #2244).
/// Control asks that machine (`guided.record`,
/// [`crate::forge::GuidedRecordAsk`]); once it has the job, control marks
/// the recording ([`GuidedOp::Recording`], with no path: the machine finds
/// the file) and answers [`GuidedMoved`]. 409 with why when the machine
/// can't (it's offline, too old, or has nothing to cut clips with), and
/// nothing is marked. Whoever may post in the room, on a running guided
/// session, with a machine of their own.
pub fn chat_room_guided_record(room: &str, id: &str) -> String {
    format!("/api/chat/rooms/{room}/guided/{id}/record")
}

/// `GET`: what the machine holding the guided session's recording is to
/// clip (Arugula #2244), [`GuidedClipsWanted`]: 409 [`RUNNING`] while it
/// runs, and a moment after while control makes its card. The machine
/// asks every so often from when it's told it's recording
/// (`guided.record`) until it has sent every clip, so a restart, or being
/// offline as it ends, loses none.
///
/// `POST` one part of a clip, its bytes as they are, with
/// [`GuidedClipQuery`]: once it ended and has its card. The still
/// first, answered its file ([`crate::chat::ChatFile`]); then the video,
/// naming the still, answered the [`crate::guided_card::GuidedClip`] as the
/// card now has it. Control keeps both as chat files in a reply under the
/// card, and once the row is filed, in its issue's thread too. Only the
/// machine [`GuidedRecording::machine`] names (403 otherwise); 409 while
/// the guided session runs or has no card.
pub fn agent_room_guided_clips(room: &str, id: &str) -> String {
    format!("/api/daemon/chat/rooms/{room}/guided/{id}/clips")
}

/// The most one part of a clip is, in bytes: the body control takes at
/// [`agent_room_guided_clips`], past its 1 MB for other signed requests. A
/// 30 s clip at 720p is a few MB even of a busy screen.
pub const CLIP_BODY_MAX: usize = 32 << 20;

/// `POST` a [`GuidedClipsNote`]: the machine holding the recording couldn't
/// make clips, and why, for the card to say (Arugula #2244). As
/// [`agent_room_guided_clips`].
pub fn agent_room_guided_clips_note(room: &str, id: &str) -> String {
    format!("/api/daemon/chat/rooms/{room}/guided/{id}/clips/note")
}

/// The most steps a guided session has.
pub const STEPS_MAX: usize = 100;
/// The most characters of a step's id.
pub const STEP_ID_MAX: usize = 40;
/// The most characters of a step's title, `see`, `snag_if` or group.
pub const STEP_TEXT_MAX: usize = 2_000;
/// The most characters of a log entry's text.
pub const ENTRY_TEXT_MAX: usize = 4_000;
/// The most entries a guided session's log keeps: a move past it is
/// refused (409).
pub const ENTRIES_MAX: usize = 5_000;
/// The most characters of a move's key ([`GuidedMove::key`]).
pub const KEY_MAX: usize = 120;
/// The most characters of a speaker's name ([`GuidedMove::speaker`]).
pub const SPEAKER_NAME_MAX: usize = 120;

/// The reason of a start refused because the room has a guided session
/// running (409).
pub const RUNNING: &str = "guided_running";

/// A guided session as it is now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedSession {
    /// `gds_…`.
    pub id: String,
    /// The room whose call it's on.
    pub room: String,
    /// The room's project, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub project: Option<String>,
    /// What it's called: [`GuidedStart::title`], else its section's
    /// heading.
    pub title: String,
    /// Where its steps came from. None when they were given outright.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub script: Option<GuidedScript>,
    /// The steps, in order.
    #[serde(default)]
    pub steps: Vec<GuidedStep>,
    /// The current step's id. None once every step is past the last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub current: Option<String>,
    /// The clock: when it started, in ms since the epoch (control's).
    pub started_at: u64,
    /// When it ended. None while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub ended_at: Option<u64>,
    pub runner: GuidedRunner,
    #[serde(default)]
    pub findings: GuidedFindings,
    /// The screen recording made with it, once someone marks its start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub recording: Option<GuidedRecording>,
    /// The earlier guided session this one is the next run of
    /// ([`GuidedStart::continues`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub continues: Option<String>,
    /// Who started it.
    pub started_by: GuidedBy,
    /// Once it ended (Arugula #2243): the card its runner answers, with
    /// its summary and proposed rows. None while it runs, and for a
    /// moment after it ends while control makes the card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub card: Option<crate::guided_card::GuidedCardRef>,
    /// One more for each change: a page with this `rev` has it all.
    #[serde(default)]
    pub rev: u64,
    /// Its log, oldest first: all of it, or what came after
    /// [`GuidedQuery::after`].
    #[serde(default)]
    pub log: Vec<GuidedEntry>,
}

impl GuidedSession {
    /// A step by its id.
    pub fn step(&self, id: &str) -> Option<&GuidedStep> {
        self.steps.iter().find(|s| s.id == id)
    }

    /// The current step, if there is one.
    pub fn current_step(&self) -> Option<&GuidedStep> {
        self.current.as_deref().and_then(|c| self.step(c))
    }

    /// The step after the current one, if there is one.
    pub fn next_step(&self) -> Option<&GuidedStep> {
        let i = self.steps.iter().position(|s| Some(&s.id) == self.current.as_ref())?;
        self.steps.get(i + 1)
    }

    /// The steps still to run: open or skipped.
    pub fn left(&self) -> impl Iterator<Item = &GuidedStep> {
        self.steps.iter().filter(|s| matches!(s.state, StepState::Open | StepState::Skipped))
    }
}

/// Where a guided session's steps came from: a project Doc's section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedScript {
    /// The Doc, `pdc_…`.
    pub doc: String,
    /// Its project, `prj_…`.
    pub project: String,
    /// The section's id (`s2`).
    pub section: String,
    /// The section's heading, as it was when the guided session started.
    #[serde(default)]
    pub heading: String,
}

/// One step of a guided session's script.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedStep {
    /// Its id, unique in the script: the script's own (`a1`), else its
    /// place (`1`, `2`…).
    #[serde(default)]
    pub id: String,
    /// What to do, or the question to ask. Markdown.
    pub title: String,
    /// What you should see. Markdown; empty when the script doesn't say.
    #[serde(default)]
    pub see: String,
    /// What counts as a snag. Markdown; empty when the script doesn't say.
    #[serde(default)]
    pub snag_if: String,
    /// How long it should take, in seconds: the script's Budget, Time or
    /// Min column (or a list item's `Budget:` line). None when it doesn't
    /// say. A step over its budget is a snag even if nothing went wrong.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub budget: Option<u64>,
    /// The heading it's under in the script ("Step (a): own conversation
    /// in a pane"), when it's under one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub group: Option<String>,
    #[serde(default)]
    pub state: StepState,
    /// When its state last changed, in ms since the epoch. None while it's
    /// never been marked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub at: Option<u64>,
}

/// Where a step is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    /// Not run yet, or put back.
    #[default]
    Open,
    /// It did what the script said.
    Passed,
    /// It didn't: a snag, with what happened in the log.
    Snagged,
    /// Jumped over for now: offered again at the end.
    Skipped,
}

impl StepState {
    /// The word for it.
    pub fn word(self) -> &'static str {
        match self {
            StepState::Open => "open",
            StepState::Passed => "passed",
            StepState::Snagged => "snagged",
            StepState::Skipped => "skipped",
        }
    }
}

/// Who runs a guided session: whose talker carries its script on the call,
/// and whose Needs you gets what it found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedRunner {
    pub kind: RunnerKind,
    /// A chief of staff's owner, an account. Default: whoever starts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub account: Option<String>,
    /// A lead's board, `brd_…`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub board: Option<String>,
    /// As people read it ("Jake's chief of staff", "Guided sessions'
    /// lead"): control's, set when it starts.
    #[serde(default)]
    pub name: String,
}

/// What kind of runner.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum RunnerKind {
    /// A person's chief of staff.
    #[default]
    ChiefOfStaff,
    /// A board's lead.
    Lead,
}

/// Where what a guided session finds goes: the summary and its rows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedFindings {
    /// The issue its summary is posted on, `iss_…`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub issue: Option<String>,
    /// The board its rows are filed on, `brd_…`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub board: Option<String>,
}

/// A screen recording made alongside a guided session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedRecording {
    /// The machine holding it, by id.
    pub machine: String,
    /// When it started, in ms since the epoch: an entry is `at - this`
    /// into the video.
    pub at: u64,
    /// Where it is on that machine, when it's known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub path: Option<String>,
}

/// What [`chat_room_guided_record`] takes: the machine recording the
/// screen, by id: one of the person's own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedRecordStart {
    pub machine: String,
}

/// What [`chat_room_guided_record`] answers a `GET`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedRecorders {
    #[serde(default)]
    pub machines: Vec<GuidedRecorder>,
}

/// A machine that can record a guided session's screen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedRecorder {
    pub id: String,
    pub name: String,
}

/// What [`agent_room_guided_clips`] takes with a part's bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedClipQuery {
    /// The log entry it's around, by its `seq`: a snag or a note.
    pub seq: u64,
    /// `still` or `video`.
    pub part: String,
    /// Its span in the recording, in ms from the recording's start.
    pub from_ms: u64,
    pub to_ms: u64,
    /// The entry's time in the recording, in ms: where the still is.
    pub at_ms: u64,
    /// When the recording really started, in ms since the epoch, as its
    /// file says (its end less its length): the card's times are put right
    /// by it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub recording_at: Option<u64>,
    /// With the video: the still's file, as its own upload answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub still: Option<String>,
}

/// What [`agent_room_guided_clips`] answers a `GET`: the snags and notes to
/// clip, with when each was said, and those control has clips for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedClipsWanted {
    /// The guided session's title, for the clips' file names.
    pub title: String,
    pub started_at: u64,
    pub ended_at: u64,
    /// The recording as marked: its machine, when it was said to start,
    /// and its file when that's known.
    pub recording: GuidedRecording,
    /// Each snag and note the card proposes a row for, oldest first.
    #[serde(default)]
    pub entries: Vec<GuidedClipAt>,
    /// The entries (their `seq`) control has a clip of already.
    #[serde(default)]
    pub done: Vec<u64>,
    /// The machine said it couldn't make them ([`GuidedClipsNote`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub noted: bool,
}

/// A snag or note to clip, and when it was said.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedClipAt {
    pub seq: u64,
    /// In ms since the epoch.
    pub at: u64,
}

/// What [`agent_room_guided_clips_note`] takes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedClipsNote {
    /// Why there are no clips, in a line a person reads ("The recording is
    /// on the Desktop, which Arugula can't read here…"). At most
    /// [`ENTRY_TEXT_MAX`] characters.
    pub note: String,
}

/// Who did something to a guided session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedBy {
    /// `account` (a person on the page), `agent` (a machine's agent, as
    /// its owner), `character` (a talker on the call) or `arugula` (control
    /// itself: it ended as its call ended, Arugula #2243). As a speaker
    /// ([`GuidedEntry::speaker`]), also `guest` (a guest's join on the
    /// call).
    pub kind: String,
    /// The account, the character (`chr_…`) or the guest's join. Empty for
    /// a speaker whose account isn't known.
    pub id: String,
    /// As people read it.
    #[serde(default)]
    pub name: String,
}

/// One line of a guided session's log.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedEntry {
    /// Its place in the log, from 1.
    pub seq: u64,
    /// When it was said or done, in ms since the epoch.
    pub at: u64,
    /// The step it's about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub step: Option<String>,
    pub kind: EntryKind,
    /// A note's, a snag's, a question's or an answer's words; empty for a
    /// move.
    #[serde(default)]
    pub text: String,
    /// Who made the move: on a call, the talker.
    pub by: GuidedBy,
    /// Who said it on the call, when the move was someone's words there
    /// (Arugula #2258): the transcript's speaker, as the move gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub speaker: Option<GuidedBy>,
}

impl GuidedEntry {
    /// Who it's from, as people read it: its speaker when it has one, else
    /// who made the move.
    pub fn said_by(&self) -> &GuidedBy {
        self.speaker.as_ref().unwrap_or(&self.by)
    }
}

/// What a [`GuidedEntry`] is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "schema", schemars(transform = crate::open_enum))]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    /// It started: the clock's zero. Its step is the first.
    Started,
    /// The current step moved to `step`.
    #[default]
    Moved,
    /// `step` passed.
    Passed,
    /// `step` snagged: the text is what happened.
    Snagged,
    /// `step` was skipped for now.
    Skipped,
    /// `step` was put back to open.
    Reopened,
    /// A note, logged with no answer.
    Note,
    /// A question someone asked.
    Question,
    /// What the talker answered.
    Answer,
    /// The recording's start was marked.
    Recording,
    /// It ended.
    Ended,
    /// A kind this side doesn't know yet.
    #[serde(other)]
    Other,
}

/// What [`chat_room_guided_one`] reads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedQuery {
    /// Only the log entries after this `seq`. Default: all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub after: Option<u64>,
}

/// `POST` [`chat_room_guided`]: start a guided session on the room's call.
/// Its steps come from `doc`'s `section`, or are `steps`; one or the other.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedStart {
    /// The Doc, `pdc_…`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub doc: Option<String>,
    /// The Doc's project. Default: the room's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub project: Option<String>,
    /// The section: its id (`s2`) or its heading, any case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub section: Option<String>,
    /// Or the steps themselves (their `state` and `at` are ignored).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<GuidedStep>>"))]
    pub steps: Vec<GuidedStep>,
    /// What to call it. Default: the section's heading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub title: Option<String>,
    /// Who runs it. Default: the starter's chief of staff.
    #[serde(default)]
    pub runner: GuidedRunner,
    #[serde(default)]
    pub findings: GuidedFindings,
    /// The next run of an earlier guided session that ended (`gds_…`, one
    /// whose room the starter reads), instead of `doc` or `steps`: its
    /// script and steps are copied with their states, as context, and it
    /// starts at the first step still open or skipped. Its title, runner
    /// and findings are the earlier one's unless given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub continues: Option<String>,
}

/// `POST` [`chat_room_guided_moves`]: one move.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedMove {
    #[serde(flatten)]
    pub op: GuidedOp,
    /// The move's own name, at most [`KEY_MAX`] characters: made again
    /// with the same key, control answers what it did the first time
    /// (`again`) and changes nothing, so a move whose answer was lost can
    /// be made again safely. A talker names one by the line it heard.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub key: Option<String>,
    /// When it was said, in ms since the epoch: a talker's heard line's
    /// start, so a note keeps its time on the call, not its arrival's.
    /// Kept between [`GuidedSession::started_at`] and now. Default: now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub at: Option<u64>,
    /// Who said it, when the move is someone's words on a call (Arugula
    /// #2258): a talker's heard line's speaker, by their join's `kind` and
    /// `id` and the name they're shown by. Kept on each entry the move
    /// logs ([`GuidedEntry::speaker`]); the move is still `by` its maker.
    /// Control keeps an `account`'s id only when that account joined the
    /// room's call, and names it; a name is cut to [`SPEAKER_NAME_MAX`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub speaker: Option<GuidedBy>,
}

/// What a [`GuidedMove`] does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum GuidedOp {
    /// Make `step` the current one.
    Go { step: String },
    /// The next step. With `from`, only if that's the current one: two
    /// people saying "next" at once move it once.
    Next {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        from: Option<String>,
    },
    /// The step before, as [`GuidedOp::Next`].
    Back {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        from: Option<String>,
    },
    /// Mark a step (default the current one) passed, snagged, skipped or
    /// open again, with what happened (a snag's words). With `next`, and
    /// the step the current one, then move to the next step too.
    Mark {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        step: Option<String>,
        state: StepState,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
        next: bool,
    },
    /// Log a note, a question or an answer to a step (default the
    /// current one). `kind` is `note`, `question` or `answer`.
    Log {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        step: Option<String>,
        kind: EntryKind,
        text: String,
    },
    /// Mark where the screen recording started.
    Recording { recording: GuidedRecording },
    /// End it. Its open and skipped steps stay so, for the next run.
    End {},
}

impl Default for GuidedOp {
    fn default() -> Self {
        GuidedOp::Next { from: None }
    }
}

/// What a [`GuidedMove`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedMoved {
    /// The guided session as it is now, its `log` empty: the move's own
    /// are `entries`, and a page that wants more reads after its last.
    pub session: GuidedSession,
    /// The entries the move logged: none for one that changed nothing (a
    /// `next` from a step that's no longer current).
    #[serde(default)]
    pub entries: Vec<GuidedEntry>,
    /// The move's key was used already: nothing changed, and `entries` are
    /// what it logged the first time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub again: bool,
}

/// A Doc section's steps (`markdown`, its body), for a guided session.
///
/// A **table** is a script when its header row names what to do (`Do`,
/// `What`, `Task`, `Question`, …) and at least one of what you should see
/// (`You should see`, `See`, `Expect`, `Listen for`) and what counts as a
/// snag (`Snag if`, `Snag`, `Fails if`); its id column (`#`, `Id`, `Step`)
/// names the steps. Every such table counts, in order, each step under the
/// heading above it. With no such table, the section's top-level list
/// items are the steps (an interview guide's questions), each item's own
/// `You should see:` and `Snag if:` lines read into it. At most
/// [`STEPS_MAX`] steps; each text cut to [`STEP_TEXT_MAX`]. Ids are made
/// unique (`a1`, then `a1-2`), and a step with none is numbered by place.
pub fn parse_steps(markdown: &str) -> Vec<GuidedStep> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut steps = tables(&lines);
    if steps.is_empty() {
        steps = list(&lines);
    }
    steps.truncate(STEPS_MAX);
    for (i, s) in steps.iter_mut().enumerate() {
        if s.id.is_empty() {
            s.id = (i + 1).to_string();
        }
    }
    unique(steps.iter_mut().map(|s| &mut s.id));
    steps
}

/// One prep task of a script (Arugula #2245): something set up before the
/// clock starts, such as the test machine's user or the history it holds.
/// The runner reads a section's prep (`guided_session` kind `prep`), does
/// what it can, and tells the tester what's left before it starts the
/// guided session. Read from the Doc, never kept on the guided session:
/// on no route, only in the `prep` kind's answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GuidedPrep {
    /// Its id, unique in the script: the script's own (`p1`), else `p` and
    /// its place.
    pub id: String,
    /// What to set up. Markdown.
    pub title: String,
    /// How to tell it's done. Markdown; empty when the script doesn't say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<String>"))]
    pub done_when: String,
    pub who: PrepWho,
    /// The heading it's under in the script, when it's under one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub group: Option<String>,
}

/// Who does a prep task.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum PrepWho {
    /// The guided session's runner, with its own tools, before the clock.
    #[default]
    Runner,
    /// The tester: the runner only lists it for them.
    Tester,
}

/// A Doc section's prep (`markdown`, its body), for a guided session.
///
/// Every table whose header row has a `Prep` column (or `Set up`, `Before
/// the clock`) is prep, in order, never steps: beside it, `Done when` (or
/// `Ready when`, `Check`) says how to tell it's done, `Who` who does it (a
/// `tester`, `you` or `person` is the tester's; anything else, or nothing,
/// is the runner's), and `#` or `Id` names it. At most [`STEPS_MAX`];
/// each text cut to [`STEP_TEXT_MAX`]. A section with no such table has
/// no prep.
pub fn parse_prep(markdown: &str) -> Vec<GuidedPrep> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut out = vec![];
    each_table(&lines, |group, line, rows| {
        let cols: Vec<Option<Col>> = cells(line).iter().map(|c| col_of(c)).collect();
        let at = |want: Col| cols.iter().position(|c| *c == Some(want));
        let Some(prep) = at(Col::Prep) else { return };
        let (id, done_when, who) = (at(Col::Id), at(Col::DoneWhen), at(Col::Who));
        for row in rows {
            let row = cells(row.trim());
            let cell = |c: Option<usize>| c.and_then(|c| row.get(c)).map(|s| s.trim().to_owned()).unwrap_or_default();
            let title = cell(Some(prep));
            if title.is_empty() {
                continue;
            }
            let who = match plain(&cell(who)).to_lowercase().as_str() {
                "tester" | "the tester" | "you" | "person" | "the person" => PrepWho::Tester,
                _ => PrepWho::Runner,
            };
            out.push(GuidedPrep {
                id: cut(&plain(&cell(id)), STEP_ID_MAX),
                title: cut(&title, STEP_TEXT_MAX),
                done_when: cut(&cell(done_when), STEP_TEXT_MAX),
                who,
                group: group.map(|g| cut(g, STEP_TEXT_MAX)),
            });
        }
    });
    out.truncate(STEPS_MAX);
    for (i, p) in out.iter_mut().enumerate() {
        if p.id.is_empty() {
            p.id = format!("p{}", i + 1);
        }
    }
    unique(out.iter_mut().map(|p| &mut p.id));
    out
}

/// What a column of a script's table is.
#[derive(Clone, Copy, PartialEq)]
enum Col {
    Id,
    Do,
    See,
    Snag,
    /// A budget, and the unit a bare number in it is in, in seconds.
    Budget(u64),
    /// A prep table's (Arugula #2245): what to set up, how to tell it's
    /// done, and who does it.
    Prep,
    DoneWhen,
    Who,
}

fn col_of(header: &str) -> Option<Col> {
    let h = plain(header).to_lowercase();
    let h = h.trim_end_matches(['?', ':', '.']).trim();
    // `Budget (s)`, `Time (min)`: the unit a bare number is in.
    let (h, unit) = match h.split_once('(') {
        Some((base, unit)) => (base.trim(), unit_secs(unit.trim_end_matches(')').trim())),
        None => (h, None),
    };
    match h {
        "budget" | "time" | "time budget" | "clock" => Some(Col::Budget(unit.unwrap_or(60))),
        "min" | "mins" | "minutes" => Some(Col::Budget(60)),
        "sec" | "secs" | "seconds" => Some(Col::Budget(1)),
        "#" | "id" | "no" | "n" | "step #" | "step" => Some(Col::Id),
        "do" | "what" | "what to do" | "task" | "action" | "try" | "question" | "ask" | "prompt" => Some(Col::Do),
        "you should see" | "should see" | "see" | "expect" | "expected" | "you see" | "listen for" => Some(Col::See),
        "snag if" | "snag" | "snag when" | "fails if" | "fail if" | "it's a snag if" => Some(Col::Snag),
        "prep" | "set up" | "setup" | "before the clock" => Some(Col::Prep),
        "done when" | "ready when" | "check" => Some(Col::DoneWhen),
        "who" | "by" => Some(Col::Who),
        _ => None,
    }
}

/// Each table in `lines` outside a code block: the heading above it, its
/// header row and its rows.
fn each_table<'a>(lines: &[&'a str], mut f: impl FnMut(Option<&str>, &'a str, &[&'a str])) {
    let mut group: Option<String> = None;
    let mut fence = false;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            fence = !fence;
        }
        if fence {
            i += 1;
            continue;
        }
        if let Some(h) = heading(line) {
            group = Some(h);
        }
        let is_table = line.starts_with('|') && lines.get(i + 1).is_some_and(|l| separator(l.trim()));
        if !is_table {
            i += 1;
            continue;
        }
        let from = i + 2;
        i = from;
        while i < lines.len() && lines[i].trim().starts_with('|') {
            i += 1;
        }
        f(group.as_deref(), line, &lines[from..i]);
    }
}

/// The steps of every script table in `lines`. A prep table (one with a
/// `Prep` column) is never steps.
fn tables(lines: &[&str]) -> Vec<GuidedStep> {
    let mut out = vec![];
    each_table(lines, |group, line, rows| {
        let cols: Vec<Option<Col>> = cells(line).iter().map(|c| col_of(c)).collect();
        let at = |want: Col| cols.iter().position(|c| *c == Some(want));
        let budget = cols.iter().enumerate().find_map(|(i, c)| match c {
            Some(Col::Budget(unit)) => Some((i, *unit)),
            _ => None,
        });
        // A "Step" header names what to do when nothing else does.
        let (id, todo) = match (at(Col::Id), at(Col::Do)) {
            (Some(id), None) if plain(cells(line)[id].as_str()).eq_ignore_ascii_case("step") => (None, Some(id)),
            other => other,
        };
        let (see, snag) = (at(Col::See), at(Col::Snag));
        if todo.is_none() || (see.is_none() && snag.is_none()) || at(Col::Prep).is_some() {
            return;
        }
        for row in rows {
            let row = cells(row.trim());
            let cell = |c: Option<usize>| c.and_then(|c| row.get(c)).map(|s| s.trim().to_owned()).unwrap_or_default();
            let title = cell(todo);
            if !title.is_empty() {
                out.push(GuidedStep {
                    id: cut(&plain(&cell(id)), STEP_ID_MAX),
                    title: cut(&title, STEP_TEXT_MAX),
                    see: cut(&cell(see), STEP_TEXT_MAX),
                    snag_if: cut(&cell(snag), STEP_TEXT_MAX),
                    budget: budget.and_then(|(c, unit)| duration(&cell(Some(c)), unit)),
                    group: group.map(|g| cut(g, STEP_TEXT_MAX)),
                    ..Default::default()
                });
            }
        }
    });
    out
}

/// The steps of a section with no script table: its top-level list items.
fn list(lines: &[&str]) -> Vec<GuidedStep> {
    let mut out: Vec<GuidedStep> = vec![];
    let mut group: Option<String> = None;
    let mut fence = false;
    for raw in lines {
        let line = raw.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            fence = !fence;
        }
        if fence {
            continue;
        }
        if let Some(h) = heading(line) {
            group = Some(h);
            continue;
        }
        let top = !raw.starts_with([' ', '\t']);
        match item(line) {
            Some(text) if top => out.push(GuidedStep {
                title: cut(text, STEP_TEXT_MAX),
                group: group.as_deref().map(|g| cut(g, STEP_TEXT_MAX)),
                ..Default::default()
            }),
            Some(text) => {
                let Some(step) = out.last_mut() else { continue };
                if let Some(see) = labelled(text, &["you should see", "should see", "see", "expect", "listen for"]) {
                    step.see = cut(see, STEP_TEXT_MAX);
                } else if let Some(snag) = labelled(text, &["snag if", "snag", "fails if"]) {
                    step.snag_if = cut(snag, STEP_TEXT_MAX);
                } else if let Some(budget) = labelled(text, &["budget", "time"]) {
                    step.budget = duration(budget, 60);
                }
            }
            None => {}
        }
    }
    out
}

/// The seconds in one of a time's units: `s`, `min`, `h` and their
/// longer words.
fn unit_secs(unit: &str) -> Option<u64> {
    match unit {
        "s" | "sec" | "secs" | "second" | "seconds" => Some(1),
        "m" | "min" | "mins" | "minute" | "minutes" => Some(60),
        "h" | "hr" | "hrs" | "hour" | "hours" => Some(3600),
        _ => None,
    }
}

/// A budget's seconds: `2 min`, `90 s`, `1 min 30 s`, `1:30` (m:ss), or a
/// bare number in `unit` seconds, with Markdown and `≤`, `<` or `~` before
/// it ignored. None for anything else, or nothing.
fn duration(text: &str, unit: u64) -> Option<u64> {
    let t = plain(text).to_lowercase();
    let t = t.trim_start_matches(['≤', '<', '=', '~', ' ']).trim();
    if let Some((m, s)) = t.split_once(':') {
        let (m, s): (u64, u64) = (m.trim().parse().ok()?, s.trim().parse().ok()?);
        return (s < 60).then_some(m * 60 + s).filter(|&n| n > 0);
    }
    let mut total = 0f64;
    let mut rest = t;
    let mut any = false;
    while !rest.is_empty() {
        let n_end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
        let n: f64 = rest[..n_end].parse().ok()?;
        rest = rest[n_end..].trim_start();
        let w_end = rest.find(|c: char| !c.is_alphabetic()).unwrap_or(rest.len());
        let secs = match &rest[..w_end] {
            "" => unit,
            w => unit_secs(w)?,
        };
        total += n * secs as f64;
        any = true;
        rest = rest[w_end..].trim_start_matches([',', ' ']);
    }
    let secs = total.round() as u64;
    (any && secs > 0).then_some(secs)
}

/// A Markdown heading's text.
fn heading(line: &str) -> Option<String> {
    let rest = line.trim_start_matches('#');
    let level = line.len() - rest.len();
    ((1..=6).contains(&level) && rest.starts_with(' ')).then(|| rest.trim().to_owned())
}

/// A list item's text: `- x`, `* x`, `+ x`, `1. x` or `1) x`.
fn item(line: &str) -> Option<&str> {
    if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).or_else(|| line.strip_prefix("+ "))
    {
        return Some(rest.trim()).filter(|r| !r.is_empty());
    }
    let digits = line.find(|c: char| !c.is_ascii_digit())?;
    let rest = line[digits..].strip_prefix(". ").or_else(|| line[digits..].strip_prefix(") "));
    rest.filter(|_| digits > 0).map(str::trim).filter(|r| !r.is_empty())
}

/// `Label: text`'s text, for one of `labels` (any case, bold or not).
fn labelled<'a>(text: &'a str, labels: &[&str]) -> Option<&'a str> {
    let (label, rest) = text.split_once(':')?;
    let label = plain(label).to_lowercase();
    let rest = rest.trim_start_matches(['*', '_']).trim();
    labels.contains(&label.trim()).then_some(rest)
}

/// A table's separator row: `|---|:--:|`.
fn separator(line: &str) -> bool {
    line.starts_with('|') && line.contains('-') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

/// A table row's cells, `\|` kept as a `|` in its cell.
fn cells(line: &str) -> Vec<String> {
    let inner = line.trim().strip_prefix('|').unwrap_or(line);
    let inner = inner.strip_suffix('|').filter(|i| !i.ends_with('\\')).unwrap_or(inner);
    let mut out = vec![String::new()];
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                chars.next();
                out.last_mut().unwrap().push('|');
            }
            '|' => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

/// Text without the Markdown that wraps it: `**a1**`, `` `a1` ``.
pub(crate) fn plain(s: &str) -> String {
    s.trim().trim_matches(['*', '_', '`']).trim().to_owned()
}

/// `s` cut to at most `max` characters.
pub(crate) fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => s[..i].to_owned(),
        None => s.to_owned(),
    }
}

/// Make every id unique: a second `a1` is `a1-2`.
fn unique<'a>(ids: impl Iterator<Item = &'a mut String>) {
    let mut seen = std::collections::HashSet::new();
    for s in ids {
        let mut id = s.clone();
        let mut n = 2;
        while !seen.insert(id.clone()) {
            id = format!("{s}-{n}");
            n += 1;
        }
        *s = id;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rehearsal kit's macOS checklist (#2071): its a1–c2 are the
    /// steps, each with what to see and what's a snag, under its heading.
    #[test]
    fn the_rehearsal_kits_checklist_is_its_steps() {
        let steps = parse_steps(include_str!("../fixtures/guided-rehearsal-macos.md"));
        let ids: Vec<&str> = steps.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "b1", "b2", "b3", "c1", "c2"]);
        let a1 = &steps[0];
        assert!(a1.title.starts_with("**Start the timer.** In Safari"), "{}", a1.title);
        assert!(a1.see.starts_with("It downloads `arugula-desktop-macos-arm64.dmg`"), "{}", a1.see);
        assert!(a1.snag_if.contains("sign-up wall"), "{}", a1.snag_if);
        assert_eq!(a1.group.as_deref(), Some("3 · Step (a): no account, own conversation in a pane (clock: 2 min)"));
        assert_eq!(steps[8].group.as_deref(), Some("4 · Step (b): sign in, the same work on the Overview"));
        assert_eq!(steps[12].see, "The pane in the VM moves on.");
        assert!(steps.iter().all(|s| s.state == StepState::Open && s.at.is_none()));
    }

    /// The rehearsal kit's Prep table is its prep, in order, each the
    /// runner's or the tester's, and never one of its steps.
    #[test]
    fn the_rehearsal_kits_prep() {
        let prep = parse_prep(include_str!("../fixtures/guided-rehearsal-macos.md"));
        let got: Vec<(&str, PrepWho)> = prep.iter().map(|p| (p.id.as_str(), p.who)).collect();
        use PrepWho::{Runner, Tester};
        assert_eq!(
            got,
            [("p1", Runner), ("p2", Runner), ("p3", Runner), ("p4", Tester), ("p5", Tester), ("p6", Tester)]
        );
        assert!(prep[0].title.starts_with("The VM's user has your host's short name"), "{}", prep[0].title);
        assert!(prep[0].done_when.contains("answers your host's short name"), "{}", prep[0].done_when);
        assert_eq!(prep[0].group.as_deref(), Some("Prep (before the clock)"));
        assert!(prep[5].title.contains("Record this Mac's screen"), "{}", prep[5].title);
        assert!(prep[5].done_when.contains("~/Movies/Arugula"), "{}", prep[5].done_when);
        let steps = parse_steps(include_str!("../fixtures/guided-rehearsal-macos.md"));
        assert!(steps.iter().all(|s| !s.id.starts_with('p')), "{steps:?}");
    }

    /// Prep's own headers: no id is `p` and its place, an unknown Who is
    /// the runner's, a code block's table isn't read, and a section with
    /// only list items has no prep (its items stay its steps).
    #[test]
    fn prep_tables() {
        let md = "\
| Set up | Check | By |
|---|---|---|
| History copied | It lists them | chief of staff |
| Signed in | | **You** |
| | empty, skipped | |

```
| Prep |
|---|
| not this |
```
";
        let prep = parse_prep(md);
        let got: Vec<(&str, &str, &str, PrepWho)> =
            prep.iter().map(|p| (p.id.as_str(), p.title.as_str(), p.done_when.as_str(), p.who)).collect();
        assert_eq!(
            got,
            [("p1", "History copied", "It lists them", PrepWho::Runner), ("p2", "Signed in", "", PrepWho::Tester)]
        );
        assert!(parse_steps(md).is_empty());
        let guide = "1. How do you start your day?\n2. What did you try last?\n";
        assert!(parse_prep(guide).is_empty());
        assert_eq!(parse_steps(guide).len(), 2);
        let both = "| # | Prep | Do | See |\n|---|---|---|---|\n| a | x | y | z |\n| a | x2 | | |\n";
        assert!(parse_steps(both).is_empty(), "a table with a Prep column is prep");
        assert_eq!(parse_prep(both).iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["a", "a-2"]);
    }

    /// A table that isn't a script (a timing sheet: no "you should see"
    /// or "snag if") gives no steps, and a code block's table isn't read.
    #[test]
    fn only_script_tables_count() {
        let md = "\
### Timing
| Step | What | Start | End |
|---|---|---|---|
| a1 | Download | | |

```
| # | Do | Snag if |
|---|---|---|
| x | not this | no |
```

| # | Do | Snag if |
|:-:|---|---|
| **z1** | Pipe \\| inside | Never |
";
        let steps = parse_steps(md);
        assert_eq!(steps.len(), 1, "{steps:?}");
        assert_eq!((steps[0].id.as_str(), steps[0].title.as_str()), ("z1", "Pipe | inside"));
        assert_eq!((steps[0].see.as_str(), steps[0].snag_if.as_str()), ("", "Never"));
        assert_eq!(steps[0].group.as_deref(), Some("Timing"));
    }

    /// A Budget, Time or Min column gives each step its budget, in
    /// seconds, whatever unit it's written in.
    #[test]
    fn a_budget_column_is_each_steps_budget() {
        let md = "\
| # | Do | You should see | Budget |
|---|---|---|---|
| a1 | Download | The dmg | 2 min |
| a2 | Open it | A window | **≤ 90 s** |
| a3 | Look | Your work | 1:30 |
| a4 | Wait | Nothing | 3 |
| a5 | Go | Done | 1 min 30 s |
| a6 | Skip | It | soon |
";
        let budgets: Vec<Option<u64>> = parse_steps(md).iter().map(|s| s.budget).collect();
        assert_eq!(budgets, [Some(120), Some(90), Some(90), Some(180), Some(90), None]);
        let md = "| # | Do | See | Budget (s) |\n|---|---|---|---|\n| a | x | y | 45 |\n";
        assert_eq!(parse_steps(md)[0].budget, Some(45));
        let md = "| # | Do | See | Min |\n|---|---|---|---|\n| a | x | y | 2 |\n";
        assert_eq!(parse_steps(md)[0].budget, Some(120));
        let md = "1. Ask it\n   - Budget: 5 min\n";
        assert_eq!(parse_steps(md)[0].budget, Some(300));
        assert_eq!(parse_steps(include_str!("../fixtures/guided-rehearsal-macos.md"))[0].budget, None);
    }

    /// An interview guide: its questions are a list, each with its own
    /// "You should see" and "Snag if" lines, numbered by place.
    #[test]
    fn a_guides_list_is_its_steps() {
        let md = "\
Intro words.

## Warm up
1. How do you start your day?
   - **You should see:** a routine
   - Snag if: they never use a terminal
2. What did you try last?

## Close
- Anything else?
  - nested aside
";
        let steps = parse_steps(md);
        let got: Vec<(&str, &str, &str, &str)> =
            steps.iter().map(|s| (s.id.as_str(), s.title.as_str(), s.see.as_str(), s.snag_if.as_str())).collect();
        assert_eq!(
            got,
            [
                ("1", "How do you start your day?", "a routine", "they never use a terminal"),
                ("2", "What did you try last?", "", ""),
                ("3", "Anything else?", "", ""),
            ]
        );
        assert_eq!(steps[2].group.as_deref(), Some("Close"));
    }

    /// A "Step" header with no other "Do" column names what to do, ids
    /// repeat as `-2`, and an empty one is its place.
    #[test]
    fn step_headers_and_ids() {
        let md = "\
| Step | You should see |
|---|---|
| Open it | A window |
| Close it | Nothing |
";
        let steps = parse_steps(md);
        assert_eq!(steps.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["1", "2"]);
        assert_eq!(steps[0].title, "Open it");
        let md = "| # | Do | See |\n|---|---|---|\n| a | x | y |\n| a | x2 | y2 |\n";
        assert_eq!(parse_steps(md).iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["a", "a-2"]);
        assert!(parse_steps("just words, no steps").is_empty());
    }

    /// A move is its op's fields, flat, beside its key and time; an
    /// unknown entry kind reads as `other`.
    #[test]
    fn a_move_on_the_wire() {
        let m = GuidedMove {
            op: GuidedOp::Mark { step: None, state: StepState::Snagged, text: Some("a modal".into()), next: false },
            key: Some("line:1".into()),
            at: None,
            speaker: None,
        };
        let v = serde_json::to_value(&m).unwrap();
        assert_eq!(v, serde_json::json!({ "op": "mark", "state": "snagged", "text": "a modal", "key": "line:1" }));
        assert_eq!(serde_json::from_value::<GuidedMove>(v).unwrap(), m);
        // Who said it (Arugula #2258), beside the op.
        let said = serde_json::json!({
            "op": "log", "kind": "note", "text": "slow", "speaker": { "kind": "account", "id": "acc_a", "name": "Ann" },
        });
        let note: GuidedMove = serde_json::from_value(said.clone()).unwrap();
        assert_eq!(note.speaker.as_ref().map(|s| s.name.as_str()), Some("Ann"));
        assert_eq!(serde_json::to_value(&note).unwrap(), said);
        let next: GuidedMove = serde_json::from_value(serde_json::json!({ "op": "next", "from": "a3" })).unwrap();
        assert_eq!(next.op, GuidedOp::Next { from: Some("a3".into()) });
        let end: GuidedMove = serde_json::from_value(serde_json::json!({ "op": "end" })).unwrap();
        assert_eq!(end.op, GuidedOp::End {});
        let k: EntryKind = serde_json::from_value(serde_json::json!("clip")).unwrap();
        assert_eq!(k, EntryKind::Other);
    }

    #[test]
    fn current_and_next() {
        let s = GuidedSession {
            steps: parse_steps("| # | Do | See |\n|---|---|---|\n| a | x | y |\n| b | x | y |\n"),
            current: Some("a".into()),
            ..Default::default()
        };
        assert_eq!(s.current_step().map(|s| s.id.as_str()), Some("a"));
        assert_eq!(s.next_step().map(|s| s.id.as_str()), Some("b"));
        assert_eq!(s.left().count(), 2);
    }
}
