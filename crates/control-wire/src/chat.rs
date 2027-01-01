//! Chat held by control (M122, S41): a team's channels and DMs, and the
//! threads about a pane or a session, in plain text. Control numbers the
//! messages, keeps read marks, resolves mentions, pushes and searches;
//! pages read it all over `/api/chat/…` with the session cookie, and hear of
//! new messages on one Server-Sent Events stream ([`ChatLive`]).
//!
//! Daemons hold the panes, never the talk about them. What they tell
//! control is who may read each pane's or session's thread
//! ([`CHAT_READERS`], decision 2 of S41). (M124's import of the threads
//! they kept themselves before chat moved here is gone, native #203.)
//!
//! These types are new with M122, so nothing older reads them; the web
//! client's copy is generated (`just proto-ts`, the `ts` feature).

use serde::{Deserialize, Serialize};

/// A daemon says who may read its panes' and sessions' threads (`POST`),
/// [`ChatReaders`], answered [`ChatReadersStored`].
pub const CHAT_READERS: &str = "/api/daemon/chat/readers";

/// The `via` of a line the platform wrote in a room, with no author (#122:
/// an agent grant reached the room), or of an agent's log line
/// ([`ChatPost::line`], Arugula #2091).
pub const SYSTEM_VIA: &str = "system";

/// The most text a message carries, and the most of a pane it quotes.
pub const MAX_TEXT: usize = 8 * 1024;
pub const MAX_QUOTE: usize = 16 * 1024;
/// How much of a message a push shows (decision 5).
pub const PUSH_CHARS: usize = 200;

/// What a room is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum ChatKind {
    /// A team's, by name; its people are the team's roster.
    Channel,
    /// Two teammates.
    Dm,
    /// The thread about a pane, on its machine.
    Pane,
    /// The thread about a session, on its machine.
    Session,
    /// An old conversation brought in from a machine, read-only (M124;
    /// none come in since native #203, and those that did stay).
    Archive,
    /// The thread on an object (M196), by its global id: a native issue
    /// (`iss_`), a mirrored GitHub PR or issue or a Plane item (`fi_`) or a hosted
    /// workspace (`hw_`). Its people are its project's members. A board's
    /// (`brd_`) is its channel, and a project's own (`prj_`) is its
    /// #agents (Arugula #1536).
    Object,
}

/// A tag in a post in #agents or a board's channel (Arugula #1536), as
/// written (`text`, without the `@`) and as meant: a board's is its id,
/// so a rename keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ChatTag {
    /// `@channel`: every agent listed in the room.
    Channel { text: String },
    /// `@here`: the room's active agents.
    Here { text: String },
    /// `@cos`: the poster's chief of staff; with `account`
    /// (`@<person>/cos`), that person's (Arugula #1653). Either is a role of
    /// an account in the project, never a machine's.
    Cos {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        account: Option<String>,
    },
    /// `@<board>`: that board's lead, by the board's id.
    Board { board: String, text: String },
    /// `@<handle>`: a character (Arugula #1905, aru-145), the poster's
    /// that's a member of the room's project; with `account`
    /// (`@<person>/<handle>`), that person's. `Cos` is its twin for the
    /// chief of staff, whose handle is `cos`.
    Character {
        text: String,
        handle: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        account: Option<String>,
    },
}

impl ChatTag {
    /// The character this tag names, as its handle and whose it is
    /// (`None`: the poster's). `Cos` names the one with handle `cos`
    /// (`characters/cos.md`).
    pub fn character(&self) -> Option<(&str, Option<&str>)> {
        match self {
            ChatTag::Cos { account, .. } => Some(("cos", account.as_deref())),
            ChatTag::Character { handle, account, .. } => Some((handle, account.as_deref())),
            _ => None,
        }
    }
}

/// Who a post in #agents or a board's channel reached (Arugula #1536), as
/// the bus delivered it: the leads by their boards' ids (one wake for a
/// lead of several, named under each), and the rest.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatReached {
    /// The leads it reached, by their boards' ids.
    pub leads: Vec<String>,
    /// Every lead: a person's or the chief of staff's post in #agents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub all: Option<bool>,
    /// Only the active ones (`@here`), whether or not any were (Arugula
    /// #1858: an `@here` that found none says so).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub active: Option<bool>,
    /// The chief of staff (`@cos`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub cos: Option<bool>,
    /// How many chiefs of staff it reached, when more than `@cos`'s one can
    /// be: `@here` in #agents reaches every live one (Arugula #1858).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub chiefs: Option<u32>,
    /// A board channel's workers it reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub workers: Option<u32>,
}

/// What a daemon's thread is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum ChatTargetKind {
    Pane,
    Session,
    /// An object, by its global id, on no machine (M196): only opened by
    /// people, never in a daemon's reader list.
    Object,
}

impl ChatTargetKind {
    pub fn kind(self) -> ChatKind {
        match self {
            ChatTargetKind::Pane => ChatKind::Pane,
            ChatTargetKind::Session => ChatKind::Session,
            ChatTargetKind::Object => ChatKind::Object,
        }
    }
}

/// Someone, as the reader sees them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatPerson {
    pub account: String,
    pub name: String,
    /// They've paused their notifications (do not disturb, #115): a moon
    /// on their avatar. Only that it's on, never until when or why.
    #[serde(default)]
    pub dnd: bool,
    /// In a thread's repliers: the agent that replied for `account`, so its
    /// face is the agent mark, not its person's picture (Arugula #2019). Its
    /// person's own replies are a replier of their own. An older control
    /// leaves it out, and the replier reads as the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub agent: Option<ChatAgent>,
}

/// A room as one person sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatRoom {
    pub id: String,
    pub kind: ChatKind,
    /// The team a channel or DM is in.
    pub team: Option<String>,
    /// A channel's name (without `#`); a pane's or session's room is
    /// named `pane 2`, `session 1`.
    pub name: String,
    /// The machine a pane's or session's room is on, and its name.
    pub machine: Option<String>,
    pub machine_name: Option<String>,
    /// The pane or session id there, or an object thread's global id.
    pub target: Option<String>,
    /// The project an object thread is in (M196).
    #[serde(default)]
    pub project: Option<String>,
    /// A DM's other person (for a group DM, the first of `others`).
    pub with: Option<ChatPerson>,
    /// A DM's other people now, in account order (#117): one in a 1:1, and
    /// a group DM is named after them unless it was renamed (`name`).
    #[serde(default)]
    pub others: Vec<ChatPerson>,
    /// An invite-only channel (#118), hidden from the browser.
    #[serde(default)]
    pub private: bool,
    /// The newest message's number, and the reader's read mark.
    pub last: i64,
    pub read: i64,
    /// Messages after the read mark (not the reader's own), and how many
    /// of those mention the reader.
    pub unread: u64,
    pub mentions: u64,
    /// How much of `unread` wants the reader: what a count of it says. In
    /// an object's thread, its mentions, and on an open native issue
    /// assigned to the reader what isn't from their own agents; the rest
    /// of `unread` is only a dot on its row. In any other room, `unread`.
    #[serde(default)]
    pub wants: u64,
    /// The reader turned its pushes off (`level` is `nothing`).
    pub muted: bool,
    /// What the reader is notified of here: their own choice for the room,
    /// else their default for its kind (#113).
    #[serde(default)]
    pub level: NotifyLevel,
    /// Whether `level` is the reader's own choice for this room (else it's
    /// their default), so the menu can offer "use my default".
    #[serde(default)]
    pub level_own: bool,
    /// A channel its team's owners archived: read, not written.
    pub archived: bool,
    /// Whether the reader may post here now (a DM whose other person left
    /// the team, an archive, an archived channel: no).
    pub writable: bool,
    /// What people wrote about a channel (#119); empty when nobody has.
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub description: String,
    /// How many messages are pinned.
    #[serde(default)]
    pub pins: u32,
    /// Whether the reader may set the topic: a team can leave it to its
    /// owners.
    #[serde(default)]
    pub topic_writable: bool,
    /// A staff room (Arugula #1275): a DM of one person and their own
    /// agents, one per person per project (`project`), the chief of
    /// staff's. Only that person and the agents their grants over their
    /// DMs reach read it.
    #[serde(default)]
    pub staff: bool,
    /// The session that leads a staff room, or an issue's thread (Arugula
    /// #1439): the posts there are delivered to it, never its own, as a
    /// board thread's are to the board's lead (#414).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub lead: Option<ChatRoomLead>,
    /// The projects whose boards a post here may tag as `@<board>`, each
    /// its lead (Arugula #1582): the room's own project, or a team
    /// channel's or DM's team's projects. Empty from a server before it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<String>>"))]
    pub tag_projects: Vec<String>,
    /// The room's voice call (Arugula #1921, aru-146): present where the
    /// reader may start or join one, so a page shows its call button only
    /// then. Absent from a server without calls.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub call: Option<ChatRoomCall>,
}

/// A room's voice call as the reader sees it ([`ChatRoom::call`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatRoomCall {
    /// Who's in it now, by account, each once however many tabs or devices
    /// they joined from (Arugula #2016). Empty: nobody's on a call here.
    #[serde(default)]
    pub people: Vec<String>,
    /// The characters in it now (`chr_…`, Arugula #2002, #2016), each once.
    /// Never its transcriber. Empty from a server before it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<String>>"))]
    pub characters: Vec<String>,
    /// Their names, `people`'s then `characters`', in order, so the call
    /// button says who's on before you join. Empty from a server before it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<String>>"))]
    pub names: Vec<String>,
}

/// `POST`, no body: a token for `room`'s call (Arugula #1920), answered a
/// [`ChatCallTicket`]. Only a reader of the room gets one (403 otherwise),
/// and the call's limits answer 429.
/// A page or a native app asks it (Arugula #2179).
pub fn chat_room_call(room: &str) -> String {
    format!("/api/chat/rooms/{room}/call")
}

/// What joins a room's call ([`chat_room_call`]): its LiveKit server and a
/// short-lived token for that one room, microphone only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatCallTicket {
    /// LiveKit's address, `wss://…`.
    pub url: String,
    /// The LiveKit room: one per chat room.
    pub room: String,
    pub token: String,
    /// This join's identity in the call, a new one for each join
    /// (`account:<account>:<8 hex>`, a character's `character:<chr_…>:<8
    /// hex>`), so a person on two tabs or devices is two joins and neither
    /// takes the other's place (LiveKit's DUPLICATE_IDENTITY, which #1900's
    /// live test hit). Don't parse it: the token's metadata says whose it
    /// is, `{"kind": "account" | "character", "id": …}` (with `account`
    /// for a person, `owner` for a character), and a page groups joins by
    /// that.
    pub identity: String,
    /// The name the join is shown by.
    pub name: String,
    /// When the token stops admitting a join, in ms since the epoch.
    pub expires_at: i64,
    /// What's said on the call is transcribed into the room (aru-146): the
    /// page says so to everyone who joins.
    pub transcribed: bool,
}

/// The `via` of a call's transcript in its room (Arugula #1922, aru-146):
/// a batch of what was said, by speaker, posted for the machine whose
/// worker transcribes the call. Its `text` is the batch as Markdown, and
/// [`ChatMessage::transcript`] the same lines for a page to draw. Unread
/// like any post, but it pushes nobody and tells no agent or lead: a call
/// posts one about every 30 seconds.
pub const TRANSCRIPT_VIA: &str = "transcript";

/// `POST` a [`CallTranscriberAsk`]: the token a machine's call transcriber
/// joins `room`'s call with (Arugula #1922), answered a
/// [`ChatCallTicket`]. Signed by the machine, and only the one holding the
/// call's lease (`calls.transcribe`, [`crate::forge::CallTranscribeAsk`])
/// gets one. Its identity is `transcriber:<machine>:<8 hex>`, its metadata
/// `{"kind": "transcriber", "id": <machine>, "owner": <account>}`: it
/// hears every track and may send data and set its own attributes, but
/// publishes no audio. The daemon asks for it and hands the worker the
/// token alone; nothing on the machine holds LiveKit's secret.
pub fn agent_room_call_transcriber(room: &str) -> String {
    format!("/api/daemon/chat/rooms/{room}/call/transcriber")
}

/// What a transcriber asks its token with ([`agent_room_call_transcriber`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallTranscriberAsk {
    /// The call's lease, as `calls.transcribe` gave it: a machine whose
    /// lease has moved on (to a character's machine, or after the call
    /// ended) is refused.
    pub lease: String,
}

/// `DELETE` with a [`CallCharacterOff`]: the character control has on
/// `room`'s call couldn't join it after all (Arugula #2090), so the call
/// bar shows it off and offers Add again. Signed by the machine holding the
/// call's lease, which `calls.talk` gave it; answered 204. A character the
/// call no longer has on (taken off, or another added since) stays as it is.
pub fn agent_room_call_character(room: &str) -> String {
    format!("/api/daemon/chat/rooms/{room}/call/character")
}

/// What a machine takes a character that couldn't join off the call with
/// ([`agent_room_call_character`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallCharacterOff {
    /// The call's lease, as `calls.talk` gave it.
    pub lease: String,
    /// The character `calls.talk` asked on
    /// ([`crate::forge::CallTalkAsk::character`]).
    pub character: String,
}

/// `POST` a [`CallCharacterJoining`]: where the machine holding the call's
/// lease is in starting the call's worker for the character `calls.talk`
/// asked on (Arugula #2303), so the call bar can say why a slow join is
/// slow, and on which machine. Signed by the lease's holder; answered 204.
/// Control keeps it on the character ([`CallCharacter::joining`]) until
/// the character is on or off, and tells the room's bars to read their
/// characters again. A character the call no longer has asked on stays as
/// it is.
pub fn agent_room_call_character_joining(room: &str) -> String {
    format!("/api/daemon/chat/rooms/{room}/call/character/joining")
}

/// What a machine says of a character's join with
/// ([`agent_room_call_character_joining`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallCharacterJoining {
    /// The call's lease, as `calls.talk` gave it.
    pub lease: String,
    /// The character `calls.talk` asked on
    /// ([`crate::forge::CallTalkAsk::character`]).
    pub character: String,
    pub stage: JoinStage,
}

/// Where a machine is in starting a call's worker for a character
/// (Arugula #2303).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum JoinStage {
    /// The worker's warm-up, which runs as the daemon starts (so after
    /// each update, Arugula #2281), is still going: the worker waits on it.
    Warming,
    /// No warm-up finished here, so the worker builds its own environment
    /// first: about a minute.
    Building,
    /// The worker is warm, and only starting.
    #[default]
    Starting,
}

/// A character's join as its machine last said ([`CallCharacterJoining`],
/// Arugula #2303).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallJoining {
    pub stage: JoinStage,
    /// The machine's name as people read it ("dust"); "" for one that's
    /// gone.
    pub machine_name: String,
}

/// `POST` a [`CallTranscript`]: a batch of `room`'s call transcript
/// (Arugula #1922), posted as a [`TRANSCRIPT_VIA`] message and answered
/// [`ChatPosted`]. Signed by the machine holding the call's lease.
pub fn agent_room_call_transcript(room: &str) -> String {
    format!("/api/daemon/chat/rooms/{room}/call/transcript")
}

/// A batch of a call's transcript, about 30 seconds of it, ended at a
/// pause in the talk; or sooner, when someone pauses or resumes, or the
/// transcriber leaves.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallTranscript {
    /// The call's lease ([`CallTranscriberAsk::lease`]).
    pub lease: String,
    /// What happened, oldest first. Control keeps the last pause or resume
    /// as the call's, so a later ticket says whether it's transcribed.
    #[serde(default)]
    pub items: Vec<TranscriptItem>,
    /// The transcriber is leaving (everyone left, or it was stopped): the
    /// lease ends with this batch.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub last: bool,
    /// With `last`: the call is over, since everyone left it (Arugula
    /// #1923), not only this machine's part of it (stopped, or its lease
    /// moved to a character's machine). Control answers it with a
    /// [`CallSummaryTicket`] in [`ChatPosted::call_summary`] when there's a
    /// transcript to summarise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub ended: bool,
    /// The batch's own name (Arugula #2152), at most [`POST_KEY_MAX`]
    /// characters: posted again with the same key in the same room, control
    /// answers the post it made the first time (`again`) and keeps nothing
    /// new, so a batch whose answer was lost (a timeout) can be posted again
    /// safely, under any lease. The daemon names a batch by what's in it.
    /// Without one (a daemon before it), every batch is kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub key: Option<String>,
}

/// The `via` of a call's summary in its room (Arugula #1923): what was
/// decided, what's still open and what to do next, written from the
/// call's transcript by the machine that transcribed its end, with
/// [`ChatMessage::summary`] for a page to draw. Like a transcript batch
/// it pushes nobody and wakes no agent; unlike one, the retention sweep
/// (Arugula #1924) keeps it.
pub const SUMMARY_VIA: &str = "summary";

/// The `via` of a call's item in its room (Arugula #2219): one message
/// per call, which Arugula writes (no author) when someone joins a call
/// nobody is on, with [`ChatMessage::call`] for a page to draw. What the
/// call posts goes in its thread: its transcript batches, its talker's
/// posts and its summary, whichever machine posts them and however old
/// its daemon, since control sets their `parent`. A reply there to one of
/// them (a hand-off's answer) is a reply in the call's thread. Its `text`
/// says the call in words, for a client that doesn't draw it. It pushes
/// nobody and wakes no agent.
pub const CALL_ITEM_VIA: &str = "call";

/// A call's item as a page draws it ([`ChatMessage::call`], Arugula
/// #2219). Who's on it now is the room's ([`ChatRoom::call`]) while it's
/// on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatCall {
    /// When the first person joined it, in ms since the epoch.
    pub started_at: u64,
    /// When everyone had left it, in ms since the epoch. `None` while it's
    /// on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub ended_at: Option<u64>,
    /// Everyone who was on it, people then characters, by their names now,
    /// each once, in the order they first joined.
    #[serde(default)]
    pub people: Vec<String>,
    /// Its summary's number ([`SUMMARY_VIA`], in its thread), once it's
    /// posted: a proposal is made or dismissed through it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub summary: Option<i64>,
}

/// The `via` control gives a post made with a call's talker's credential
/// (Arugula #2006), before its character's `chr_…` ([`talker_via`]): a
/// request heard on the call, handed to the character's session in the
/// call's room. No poster can set it ([`ChatPost`] has no `via`), and the
/// character is the credential's, so it's how a session knows a hand-off
/// is its own character's talker's, not another's nor text made to look
/// like one.
pub const TALKER_VIA: &str = "talker";

/// The `via` of a post by `character`'s talker: `talker:chr_…`.
pub fn talker_via(character: &str) -> String {
    format!("{TALKER_VIA}:{character}")
}

/// The character whose talker posted a message `via` this, if one did.
pub fn talker_of(via: &str) -> Option<&str> {
    via.strip_prefix(TALKER_VIA)?.strip_prefix(':').filter(|c| !c.is_empty())
}

/// What a machine summarises a call with: control's answer to the call's
/// `last`, `ended` batch ([`CallTranscript::ended`]), carrying the
/// whole call's transcript, whichever machines posted it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallSummaryTicket {
    /// Good for one [`CallSummary`] in the room, for a while. Opaque.
    pub ticket: String,
    /// The call's first and last transcript posts.
    pub from: i64,
    pub to: i64,
    /// What was said in them, oldest first, without deleted posts.
    #[serde(default)]
    pub items: Vec<TranscriptItem>,
    /// What was done while the call ran, oldest first (Arugula #2060), so
    /// the summary marks a proposal that's already done, or a question
    /// that's answered, instead of proposing it again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<CallMade>>"))]
    pub made: Vec<CallMade>,
    /// What was tracked already, apart from the call (Arugula #2127): the
    /// open issues on the boards of the projects the call's work went to,
    /// the open asks on their rows, and the issues closed there lately, so
    /// the summary marks a proposal as already tracked instead of
    /// proposing it again. Only [`CallMadeKind::Issue`] and
    /// [`CallMadeKind::Ask`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<CallMade>>"))]
    pub tracked: Vec<CallMade>,
    /// Control takes [`CallProposalKind::Todo`] proposals (Arugula #2133).
    /// Without it (an older control, which refuses the kind), a machine
    /// sends none: what would be one goes as an open question.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub todos: bool,
}

/// What a [`CallMade`] is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CallMadeKind {
    /// A native issue filed in the room's project.
    #[default]
    Issue,
    /// An ask raised on a row of one of the project's boards.
    Ask,
    /// An ask on one of them answered.
    Answer,
    /// A post in the room that isn't the transcript: a hand-off, or an
    /// agent saying what it did.
    Post,
}

/// One thing done while a call ran (Arugula #2060), in its room or its
/// room's project, as control saw it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallMade {
    pub kind: CallMadeKind,
    /// An issue's `#N`, or an ask's row's item. None for a post.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub item: Option<String>,
    /// A post's seq in the room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub seq: Option<i64>,
    /// Where an issue or an ask is, for a link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub url: Option<String>,
    /// An issue's title, an ask's question (and its answer), or a post's
    /// text, clipped.
    pub title: String,
    /// Who did it, by name.
    #[serde(default)]
    pub by: String,
    /// The agent session that posted a post, by its name (Arugula #2150):
    /// a board's lead, say, apart from the person it posts as.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub agent: Option<String>,
    /// In ms since the epoch.
    pub at: u64,
    /// A tracked issue that's closed (Arugula #2127): done, lately.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub closed: bool,
    /// A tracked issue that's there because the call named it, its `#N`
    /// said or posted in the room while it ran (Arugula #2248), though no
    /// board row holds it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub named: bool,
}

/// `POST` a [`CallSummary`]: `room`'s call's summary (Arugula #1923),
/// posted as a [`SUMMARY_VIA`] message and answered [`ChatPosted`]. Signed
/// by the machine the [`CallSummaryTicket`] went to.
pub fn agent_room_call_summary(room: &str) -> String {
    format!("/api/daemon/chat/rooms/{room}/call/summary")
}

/// A call's summary as its machine posts it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallSummary {
    /// [`CallSummaryTicket::ticket`].
    pub ticket: String,
    pub summary: ChatCallSummary,
}

/// `POST` a [`CallSummariesAsk`] (Arugula #2173): tickets for the calls
/// that ended with no summary, because their machine restarted, their
/// worker died or the machine updated mid-call, and so never sent an
/// `ended` batch. Answered [`CallSummaries`]. Signed by the machine with
/// its own credential.
pub fn agent_call_summaries() -> String {
    "/api/daemon/chat/call/summaries".to_owned()
}

/// What [`agent_call_summaries`] asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallSummariesAsk {
    /// One room's call, by hand: its transcript posts after the room's
    /// last summarised call, up to [`CallSummariesAsk::to`], and only for
    /// a machine of the account that transcribed them. Without it, each
    /// call this machine transcribed last that's over with no summary: no
    /// worker on it and nobody on it, its posts after the room's last
    /// summarised call, lately; and each ticket of this machine's that ran
    /// out unused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub room: Option<String>,
    /// With `room`: its last transcript post to summarise. Without it, the
    /// room's last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub to: Option<i64>,
    /// The rooms whose calls this machine transcribes now. A lease of its
    /// in any other room, held for a while, is one it lost (it restarted,
    /// or its worker died unheard): control ends it, so that call is over
    /// once nobody's on it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<String>>"))]
    pub transcribing: Vec<String>,
}

/// Control's answer to a [`CallSummariesAsk`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallSummaries {
    /// A ticket for each call to summarise now, as an `ended` batch's.
    #[serde(default)]
    pub calls: Vec<CallSummaryDue>,
    /// Rooms whose call this machine transcribed last that's still on
    /// (a worker or somebody is on it): ask again later.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<String>>"))]
    pub waiting: Vec<String>,
}

/// One call of [`CallSummaries::calls`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallSummaryDue {
    pub room: String,
    pub ticket: CallSummaryTicket,
}

/// A call's summary ([`SUMMARY_VIA`], Arugula #1923): `text` has the same
/// as Markdown, for agents and anything that doesn't draw it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatCallSummary {
    /// The call's transcript posts, first and last
    /// ([`CallSummaryTicket`]'s): control sets them from the ticket.
    #[serde(default)]
    pub from: i64,
    #[serde(default)]
    pub to: i64,
    /// When its first line started and its last ended, in ms since the
    /// epoch.
    pub started_at: u64,
    pub ended_at: u64,
    /// Who spoke, by the names their joins were shown by, in the order
    /// they first did.
    #[serde(default)]
    pub people: Vec<String>,
    /// What was decided.
    #[serde(default)]
    pub decisions: Vec<SummaryPoint>,
    /// What was asked and not settled.
    #[serde(default)]
    pub questions: Vec<SummaryPoint>,
    /// What someone said should be done: each a write a person on the
    /// page may make with one click, or dismiss. Never made by itself.
    #[serde(default)]
    pub proposals: Vec<CallProposal>,
    /// The project its issues go in (Arugula #2067): control's, never the
    /// machine's, set when it's posted. The room's project; in a room with
    /// none (a DM), the home project of the character on the call, in the
    /// room's zone, else the zone's owner's default project. None when
    /// there's none of those.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub files_in: Option<CallProject>,
}

/// Where a call's issues go ([`ChatCallSummary::files_in`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallProject {
    /// The project's id, `prj_…`.
    pub id: String,
    /// Its name, as it is when the summary is read.
    pub name: String,
}

/// One decision or open question in a [`ChatCallSummary`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SummaryPoint {
    pub text: String,
    /// When it was said, in ms since the epoch: the line it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub at: Option<u64>,
    /// An open question that something done during the call answered
    /// (Arugula #2060), or a decision recorded on an issue or an ask
    /// (Arugula #2127): that, for a link. An open question already asked
    /// on a row links that ask. Control keeps it only when it's one of its
    /// [`CallSummaryTicket::made`] or [`CallSummaryTicket::tracked`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub answered: Option<CallMade>,
}

/// What a [`CallProposal`] would make.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CallProposalKind {
    /// A native issue in [`ChatCallSummary::files_in`].
    #[default]
    Issue,
    /// A board ask on the row of the issue whose thread the room is: a
    /// decision put to a person.
    Ask,
    /// Something only one person on the call can do, themselves, outside
    /// Arugula (Arugula #2133): a to-do in their Needs you, which only
    /// they make. Its [`CallProposal::person`] says whose. Control serves
    /// none to a machine: an older one can't read the kind.
    Todo,
}

/// Something said on a call that should be done (Arugula #1923): a
/// person makes it with one click, as themselves, or dismisses it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallProposal {
    /// Its id within the summary: `p1`, `p2`…
    pub id: String,
    pub kind: CallProposalKind,
    /// An issue's title, or an ask's question.
    pub title: String,
    /// An issue's body, or why the ask is asked.
    #[serde(default)]
    pub body: String,
    /// An ask's answers, as the call put them (at most four).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<String>>"))]
    pub options: Vec<String>,
    /// Whom an ask is for, as the call named them: a name, which the page
    /// matches to a member.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub who: Option<String>,
    /// Who said it should be done, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub said_by: Option<String>,
    /// A to-do's person (Arugula #2133): the account on the call it's
    /// for, the one speaker the machine found named `who`. Control keeps it
    /// only when they spoke on the call; only they may make it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub person: Option<String>,
    /// When, in ms since the epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub at: Option<u64>,
    /// Made or dismissed, and by whom: control's, never the machine's,
    /// save that a machine may say it was done during the call (`already`,
    /// one of its [`CallSummaryTicket::made`], or tracked before it, one of
    /// its [`CallSummaryTicket::tracked`]), which control checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub done: Option<CallProposalDone>,
    /// Whether the reader may make it (Arugula #2067): control's, worked
    /// out for each reader as they read it, never kept. An issue: there's a
    /// [`ChatCallSummary::files_in`] and they may file issues there. An
    /// ask: the room is an issue's thread, that issue is on a board, and
    /// they may write in its project. False: it can only be dismissed. None
    /// from a control older than this, which didn't say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub makes: Option<bool>,
}

/// What became of a [`CallProposal`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallProposalDone {
    /// Made, or dismissed.
    pub made: bool,
    /// The account that clicked, and its name.
    pub by: String,
    pub name: String,
    /// In ms since the epoch.
    pub at: u64,
    /// What it made: an issue's `#N`, or the ask's row's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub item: Option<String>,
    /// Where that is, for a link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub url: Option<String>,
    /// It was there already (Arugula #2060), so nothing new was made:
    /// done during the call (the summary came with it so), or found when
    /// someone clicked Make. `item` and `url` are what was there; `by` is
    /// empty when it was done during the call.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub already: bool,
    /// What was there already was tracked apart from the call (Arugula
    /// #2127): an issue or an ask of [`CallSummaryTicket::tracked`], not
    /// one the call made. With `already`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub tracked: bool,
    /// What was there already was a post in the call's room (Arugula
    /// #2150), its seq: an agent saying it did the work while the call
    /// ran. With `already`, and no `item`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub seq: Option<i64>,
    /// The others that do it together with `item` (Arugula #2248): work
    /// several issues cover between them, each one of
    /// [`CallSummaryTicket::made`] or [`CallSummaryTicket::tracked`] as
    /// `item` is. With `already` and `item`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<CallItemLink>>"))]
    pub also: Vec<CallItemLink>,
}

/// An item a [`CallProposalDone`] links besides its own (Arugula #2248).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallItemLink {
    /// An issue's `#N`, or an ask's row's.
    pub item: String,
    /// Where it is, for a link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub url: Option<String>,
}

impl CallProposalDone {
    /// Its items, `item` then `also`, as a list: "#2099, #2108, #2110".
    pub fn items(&self) -> Option<String> {
        let first = self.item.as_deref()?;
        Some(std::iter::once(first).chain(self.also.iter().map(|l| l.item.as_str())).collect::<Vec<_>>().join(", "))
    }

    /// Done only by a post in the call's room (Arugula #2150): the
    /// model's judgment, not an item's match, so a person may still make
    /// it anyway.
    pub fn by_post(&self) -> bool {
        self.already && self.made && self.seq.is_some() && self.item.is_none()
    }
}

/// `POST` a [`CallProposalAct`]: make or dismiss proposal `id` of the
/// summary at `seq` in `room` (Arugula #1923), as the person signed in.
/// Making it writes as them, with what they may write: a native issue in
/// the summary's [`ChatCallSummary::files_in`] (the room's project, or for
/// a DM's call the character's home or the default project, Arugula
/// #2067), or an ask on the row of the issue whose thread the room is. The write and its mark go together: a second Make, even one
/// racing the first, is answered what the first made, and any other second
/// click finds it done (409). A Make that finds the same issue (or ask)
/// made since the call started, by its normalised title, links that one
/// as `already` instead (Arugula #2060). One done only by a post in the
/// room ([`CallProposalDone::by_post`], Arugula #2150) may still be made
/// anyway. Answered the [`CallProposal`] as
/// it is now; the room hears [`ChatLive::Changed`].
pub fn chat_room_summary_proposal(room: &str, seq: i64, id: &str) -> String {
    format!("/api/chat/rooms/{room}/summaries/{seq}/proposals/{id}")
}

/// A click on a [`CallProposal`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallProposalAct {
    /// Make it (`true`) or dismiss it.
    pub make: bool,
    /// For an ask: the member it's for (an account), when the page matched
    /// `who` or the person picked one. Required to make an ask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub who: Option<String>,
}

/// A [`ChatCallSummary`] as Markdown: the [`SUMMARY_VIA`] message's
/// `text`, the same wherever it's written.
pub fn summary_text(s: &ChatCallSummary) -> String {
    let mut out = String::from("**Call summary**");
    if !s.people.is_empty() {
        out.push_str(" · ");
        out.push_str(&s.people.join(", "));
    }
    let mut section = |title: &str, items: Vec<String>| {
        if !items.is_empty() {
            out.push_str(&format!("\n\n**{title}**\n"));
            for i in items {
                out.push_str(&format!("\n- {i}"));
            }
        }
    };
    section(
        "Decided",
        s.decisions
            .iter()
            .map(|p| match &p.answered {
                Some(CallMade { item: Some(item), .. }) => format!("{} ({item})", p.text.trim()),
                _ => p.text.trim().to_owned(),
            })
            .collect(),
    );
    section(
        "Open questions",
        s.questions
            .iter()
            .map(|p| match &p.answered {
                Some(CallMade { kind: CallMadeKind::Ask, item: Some(item), .. }) => {
                    format!("{} (asked on {item})", p.text.trim())
                }
                Some(CallMade { item: Some(item), .. }) => format!("{} (answered: {item})", p.text.trim()),
                Some(_) => format!("{} (answered in this room)", p.text.trim()),
                None => p.text.trim().to_owned(),
            })
            .collect(),
    );
    section(
        "Proposed",
        s.proposals
            .iter()
            .map(|p| {
                let kind = match (p.kind, p.who.as_deref()) {
                    (CallProposalKind::Issue, _) => "Issue".to_owned(),
                    (CallProposalKind::Ask, _) => "Ask".to_owned(),
                    (CallProposalKind::Todo, Some(who)) => format!("To-do for {}", who.trim()),
                    (CallProposalKind::Todo, None) => "To-do".to_owned(),
                };
                match p.done.as_ref().filter(|d| d.already) {
                    Some(_) if p.kind == CallProposalKind::Todo => {
                        format!("{kind}: {} (already a to-do)", p.title.trim())
                    }
                    Some(d @ CallProposalDone { item: Some(_), tracked: true, .. }) => {
                        format!("{kind}: {} (already tracked: {})", p.title.trim(), d.items().unwrap_or_default())
                    }
                    Some(d @ CallProposalDone { item: Some(_), .. }) => {
                        format!(
                            "{kind}: {} ({} {})",
                            p.title.trim(),
                            already_word(p.kind),
                            d.items().unwrap_or_default()
                        )
                    }
                    Some(CallProposalDone { seq: Some(_), .. }) => {
                        format!("{kind}: {} (done in this room)", p.title.trim())
                    }
                    _ => format!("{kind}: {}", p.title.trim()),
                }
            })
            .collect(),
    );
    out
}

/// What a proposal that was there already says before its item: "filed
/// as #2058", "asked on #2057" (Arugula #2060).
pub fn already_word(kind: CallProposalKind) -> &'static str {
    match kind {
        CallProposalKind::Issue => "filed as",
        CallProposalKind::Ask => "asked on",
        CallProposalKind::Todo => "added as",
    }
}

/// Whose a call's join is, as its token's metadata says (`kind` and `id`
/// of [`ChatCallTicket`]'s metadata): `account` and the account, or
/// `character` and the character. LiveKit vouches for it, since the token
/// is control's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallSpeaker {
    pub kind: String,
    pub id: String,
}

/// One thing in a call's transcript ([`CallTranscript`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TranscriptItem {
    /// Something one speaker said: one turn of theirs, transcribed from
    /// their own track.
    Line(TranscriptLine),
    /// Someone on the call paused transcription: from here until a
    /// `resumed`, nothing was heard.
    Paused(CallPause),
    /// Someone resumed it.
    Resumed(CallPause),
}

/// A turn on a call ([`TranscriptItem::Line`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TranscriptLine {
    pub speaker: CallSpeaker,
    /// The name their join was shown by.
    pub name: String,
    pub text: String,
    /// When the turn started and ended, in ms since the epoch.
    pub at: u64,
    pub end: u64,
}

/// Who paused or resumed a call's transcription, and when.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallPause {
    pub by: CallSpeaker,
    pub name: String,
    /// In ms since the epoch.
    pub at: u64,
}

/// `POST`, no body: a character's token for `room`'s call (Arugula #1920,
/// cloud#521), answered a [`ChatCallTicket`] under the character's name.
/// Asked with the character's credential: its talker's, for the call
/// (#2002, #2003), which reads `room`.
pub fn agent_room_call(room: &str) -> String {
    format!("/api/daemon/chat/rooms/{room}/call")
}

/// The characters a reader may bring onto `room`'s call (Arugula #2002):
/// `GET` answers [`CallCharacters`]; `POST` a [`CallCharacterAdd`] adds one,
/// answered the [`CallCharacter`] as it is now (409 with why when it can't
/// join: its machine is offline, or doesn't run talkers). The call's lease
/// moves to the machine running the character's session in the room's
/// zone, whose worker then both transcribes and speaks as it.
pub fn chat_room_call_characters(room: &str) -> String {
    format!("/api/chat/rooms/{room}/call/characters")
}

/// `DELETE`: take character `key` ([`CallCharacter::key`]) off `room`'s
/// call (Arugula #2002). Its talker leaves, and the call goes on being
/// transcribed. Answered the [`CallCharacter`] as it is now.
pub fn chat_room_call_character(room: &str, key: &str) -> String {
    format!("/api/chat/rooms/{room}/call/characters/{key}")
}

/// [`chat_room_call_characters`]' answer: the reader's own first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallCharacters {
    #[serde(default)]
    pub characters: Vec<CallCharacter>,
}

/// A character that may be on a room's call (Arugula #2002).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallCharacter {
    /// Control's handle for it in this room, to add or remove it by. Don't
    /// parse it: to anyone but its owner it isn't the `chr_…`.
    pub key: String,
    /// The name it's shown and addressed by on the call ("Chief").
    pub name: String,
    /// Its template's word (`cos`).
    pub template: String,
    /// Its owner's name as people read it.
    pub owner_name: String,
    /// Whether it's the reader's own.
    #[serde(default)]
    pub mine: bool,
    /// Whether it's on the call now.
    #[serde(default)]
    pub on: bool,
    /// Why it can't join now (its machine is offline, or doesn't run
    /// talkers); none when it can.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub cant: Option<String>,
    /// While it's asked on and not yet on: where its machine is in
    /// starting the call's worker, as that machine last said (Arugula
    /// #2303). None once it's on or off, or before its machine says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub joining: Option<CallJoining>,
}

/// `POST` [`chat_room_call_characters`]: which character to add.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallCharacterAdd {
    /// Its [`CallCharacter::key`].
    pub character: String,
}

/// The session leading a room ([`ChatRoom::lead`]): its machine, the
/// machine's name ("" for one that's gone) and the session's name there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatRoomLead {
    pub machine: String,
    pub machine_name: String,
    pub session: String,
}

/// A character's home in its zone ([`AgentRoom::home`]): its room, its
/// name and the session leading it, if one does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChatRoomHome {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<ChatRoomLead>,
}

/// `POST`, no body: the reader's staff room in `project` (Arugula #1275),
/// made the first time, answered a [`ChatRoom`]. A team's project only:
/// chat is a team's.
pub fn chat_staff_room(project: &str) -> String {
    format!("/api/chat/projects/{project}/staff")
}

/// `POST`, no body: join the call in the reader's staff room in `project`
/// with their chief of staff on it (Arugula #2180), answered a
/// [`ChatStaffCall`]. One request for what's otherwise three: the staff
/// room ([`chat_staff_room`], made the first time), a token for its call
/// ([`chat_room_call`], which starts it when nobody's on), and the chief
/// of staff added ([`chat_room_call_characters`]) when it isn't on. Asked
/// again, it's the same room and call, with a new token (each join is its
/// own identity) and the chief of staff left as it is. Refused as
/// [`chat_room_call`] is (403, 429, 503); a chief of staff that can't join
/// doesn't refuse it.
pub fn chat_staff_call(project: &str) -> String {
    format!("/api/chat/projects/{project}/staff/call")
}

/// [`chat_staff_call`]'s answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatStaffCall {
    /// The staff room, as [`chat_staff_room`] answers it.
    pub room: ChatRoom,
    /// The token to join its call with.
    pub ticket: ChatCallTicket,
    /// The reader's chief of staff, as [`chat_room_call_characters`] shows
    /// it: `on` once it's on the call, else `cant` says why it couldn't
    /// join (its machine is offline, or doesn't run talkers). None when the
    /// reader has no chief of staff whose session runs where the room is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub chief: Option<CallCharacter>,
}

/// `GET /api/chat`: every room the reader sees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatRooms {
    pub rooms: Vec<ChatRoom>,
    /// Unread replies in the threads the reader follows, and how many
    /// mention them (#106): the Threads view's badge, which the rooms'
    /// own counts leave out.
    #[serde(default)]
    pub threads_unread: u64,
    #[serde(default)]
    pub threads_mentions: u64,
    /// The same counts by room, only the rooms with something unread: what
    /// a page that lists some rooms adds up for its badge, so the Threads
    /// badge counts what its view shows. Empty from a server that doesn't
    /// say; then the two totals are all there is.
    #[serde(default)]
    pub threads_by_room: Vec<ThreadsUnread>,
    /// Chat is off for the reader (Arugula #1935): `rooms` are only those
    /// in their own scope, their personal projects' home, which needs no
    /// team's chat. Only to a reader who asked with `?home=1`, whose
    /// `GET /api/chat/live?home=1` then streams those rooms; to the rest,
    /// and from a server from before, chat off is a 403 `chat_off`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub chat_off: Option<bool>,
}

/// A room's unread followed-thread replies, and how many mention the reader
/// ([`ChatRooms::threads_by_room`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ThreadsUnread {
    pub room: String,
    pub unread: u64,
    pub mentions: u64,
}

/// `GET /api/chat/rooms/{id}`: a room and who sees it (whom `@` reaches).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatRoomDetail {
    pub room: ChatRoom,
    /// Who sees the room: a channel's or a group DM's members (#118).
    pub people: Vec<ChatPerson>,
    /// The reader may add and remove a channel's members: its creator and
    /// its team's owners.
    #[serde(default)]
    pub can_manage: bool,
    /// The agents a live grant lets read or post here (M197), for everyone
    /// in the room to see: "Jake's agents on geek can read and post here".
    #[serde(default)]
    pub agents: Vec<ChatRoomAgent>,
}

/// A machine whose agents reach a room through its owner's grant (M197).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatRoomAgent {
    /// The owner's account, and their name now.
    pub owner: String,
    pub owner_name: String,
    pub machine: String,
    pub machine_name: String,
    /// What it may do here: `threads.read`, `threads.post`, and on a
    /// native issue's thread `issues.write`.
    pub powers: Vec<String>,
    /// Whether an `@` of the machine's name reaches it here (#428): control's
    /// own check when it routes a mention, not the page's reading of `powers`.
    #[serde(default)]
    pub mentionable: bool,
    /// With `mentionable`: the names of the sessions its agents posted from
    /// in this room in the last week, newest first, at most five (#428). Only
    /// the room's detail fills it.
    #[serde(default)]
    pub sessions: Vec<String>,
    /// The handles its machine went by before it was renamed (#500): `@old`
    /// still reaches it, unless another machine here is called that now.
    /// Never sent: control resolves a mention with it, and the picker lists
    /// the current name alone.
    #[serde(skip)]
    #[cfg_attr(feature = "ts", ts(skip))]
    pub aliases: Vec<String>,
}

/// The agent that wrote a message (M197): the machine whose grant it acted
/// through, and its name now. The message's author is the machine's owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatAgent {
    pub machine: String,
    pub machine_name: String,
    /// The session that posted, as its machine called it then (#429): an
    /// agent block's title, or the Claude Code session's name. Display
    /// only; never what a permission rests on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub session: Option<String>,
}

/// A pane a message names, as the poster sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatPaneRef {
    pub machine: String,
    pub pane: String,
}

/// A pane a message names, as the reader sees it: whether its chip opens
/// for them (they may reach the machine), and the machine's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatPane {
    pub machine: String,
    pub machine_name: String,
    pub pane: String,
    pub opens: bool,
}

/// A message as the reader sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatMessage {
    /// Its number in the room. Messages brought in from a machine (M124)
    /// keep their old numbers, unless the room already had messages of its
    /// own: then they're numbered 0 and below, before control's.
    pub seq: i64,
    pub at: u64,
    /// The author's account, and their name now. Both are empty for a
    /// deleted account.
    pub author: String,
    pub name: String,
    pub text: String,
    /// Lines the poster chose from a pane, copied in (decision 1).
    pub quote: Option<String>,
    pub pane: Option<ChatPane>,
    /// The accounts it mentions, and the agents (`machine:<id>`, M198).
    pub mentions: Vec<String>,
    pub edited: Option<u64>,
    /// When it was deleted: its text, quote and pane are gone.
    pub deleted: Option<u64>,
    /// Brought in from a machine's own threads (M124): the name it had
    /// there. Someone with no account here (a tailnet login, an agent) is
    /// shown under the machine's owner, by this name.
    pub imported: Option<String>,
    /// Written by an agent on the author's machine (M197): shown as
    /// "<name>'s agent on <machine_name>".
    #[serde(default)]
    pub agent: Option<ChatAgent>,
    /// Posted for the author by a product (M237): a hud box's name, for a
    /// review written there. Shown as "<name> via <via>". [`SYSTEM_VIA`]
    /// with no author: a line the platform wrote (#122), shown apart, as
    /// plain text; with an agent: its log line ([`ChatPost::line`],
    /// Arugula #2091), shown apart likewise, under who wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub via: Option<String>,
    /// Who reacted with which emoji (#104), the first reaction first.
    /// Empty for a deleted message and for archives brought in.
    #[serde(default)]
    pub reactions: Vec<ChatReaction>,
    /// Where each machine's agent mention in it got to (#502), one per
    /// machine, by name. Empty for a message that mentions none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<ChatMentionStatus>>"))]
    pub mention_status: Vec<ChatMentionStatus>,
    /// Files and images attached (#107), in the order they were chosen.
    /// Empty for a deleted message: its files went with it.
    #[serde(default)]
    pub files: Vec<ChatFile>,
    /// Pinned (#119).
    #[serde(default)]
    pub pinned: bool,
    /// A call's transcript ([`TRANSCRIPT_VIA`], Arugula #1922): the batch's
    /// lines by speaker, and its pauses, for a page to draw. `text` has the
    /// same as Markdown. Empty for any other message.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<TranscriptItem>>"))]
    pub transcript: Vec<TranscriptItem>,
    /// A call's summary ([`SUMMARY_VIA`], Arugula #1923), with its
    /// proposals as they are now. `None` for any other message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub summary: Option<ChatCallSummary>,
    /// A call's item ([`CALL_ITEM_VIA`], Arugula #2219): when it started,
    /// whether it ended, who was on it and its summary's place. With its
    /// summary, once there is one, in `summary`. `None` for any other
    /// message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub call: Option<ChatCall>,
    /// Not something said but something that happened (#119): `author` set
    /// the topic or pinned a message. Drawn dim and centered; never
    /// counted unread, pushed, edited or reacted to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub system: Option<ChatSystem>,
    /// A reply (#106): the number of its thread's first message. The
    /// room's list has it only with `also`; the thread has it always.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub parent: Option<i64>,
    /// A reply that was also sent to the channel.
    #[serde(default)]
    pub also: bool,
    /// The thread of replies this message starts, once it has any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub thread: Option<ChatThread>,
    /// Its tags, in any room (Arugula #1536, #1582).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<ChatTag>>"))]
    pub tags: Vec<ChatTag>,
    /// Who it reached there, as the bus delivered it (Arugula #1536).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reached: Option<ChatReached>,
    /// The slug its poster gave it for watchers ([`signal_check`]'s,
    /// Arugula #1538), such as `first_run_ready`, which a page acts on too
    /// (Arugula #2451). `None` for a message posted without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub signal: Option<String>,
}

/// One attached file, as the reader sees it. `url` is control's, for the
/// room's readers only (a session cookie, or an agent's token): the same
/// path with `?download=1` downloads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatFile {
    pub id: String,
    pub name: String,
    /// What the bytes were sniffed as, never what the upload said.
    pub mime: String,
    pub kind: ChatFileKind,
    pub size: u64,
    /// An image's size in pixels, when its header gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub height: Option<u32>,
    pub url: String,
}

/// How a file is shown: `Image`, `Video` and `Audio` inline (only types
/// that are safe to render: never SVG or HTML), anything else as a card
/// that downloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum ChatFileKind {
    Image,
    Video,
    Audio,
    File,
}

/// The most one file can be, in bytes: the hosted control's limit, whose
/// files are in a bucket (Arugula #125). Each control sets its own (10 MiB
/// when it keeps them in its database) and refuses past it, so a client
/// checks this only to refuse early.
pub const MAX_FILE_BYTES: usize = 100 * 1024 * 1024;
/// The most files one message carries.
pub const MAX_FILES: usize = 10;

/// `POST /api/chat/rooms/{id}/files?name=`: the file's bytes are the body.
/// Answers [`ChatFile`]; it belongs to the uploader until a message is
/// posted with its `id` in [`ChatPost::files`] (an hour, else it's swept).
/// Agents use `/api/daemon/chat/rooms/{id}/files` the same way for a file
/// of at most [`MAX_SIGNED_FILE`], and [`agent_file_tickets`] for any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatUploadQuery {
    pub name: String,
}

/// The most a file an agent uploads signed can be: control reads a signed
/// request's body whole, to check its hash, and takes at most 1 MiB. A
/// bigger file goes up with a ticket ([`agent_file_tickets`], Arugula
/// #2416).
pub const MAX_SIGNED_FILE: usize = 1 << 20;

/// What an agent's machine asks a ticket for (Arugula #2416), signed, to
/// [`agent_file_tickets`]: one file's name and size. Control refuses it
/// when the file is past its limit, before a byte of it is sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatUploadAsk {
    pub name: String,
    pub size: u64,
}

/// A ticket for one agent's file (Arugula #2416): `POST` exactly `size`
/// bytes to `url` (a path on control, [`chat_upload`]) with no signature,
/// within a few minutes, once. Answered a [`ChatFile`], kept for the
/// machine's account's next post in the room as a signed upload's is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatUploadTicket {
    pub url: String,
    /// The most a file in chat can be on this control, in bytes.
    pub max: u64,
    /// When the ticket can no longer be used (ms).
    pub expires: u64,
}

/// A ticket's upload (Arugula #2416): `POST` the bytes; the token in the
/// path is the ticket, which nothing else takes.
pub const CHAT_UPLOADS: &str = "/api/chat/uploads";

/// Where a ticket's bytes go: [`CHAT_UPLOADS`]`/{token}`.
pub fn chat_upload(token: &str) -> String {
    format!("{CHAT_UPLOADS}/{token}")
}

/// What a system line tells of (#119).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatSystem {
    /// `topic` (its `text` is the new topic, empty when cleared),
    /// `description` (likewise), `pin` or `unpin`.
    pub kind: String,
    /// The pinned message's number, for `pin` and `unpin`.
    pub target: Option<i64>,
}

/// The longest topic and description (#119), in characters.
pub const MAX_TOPIC: usize = 250;
pub const MAX_DESCRIPTION: usize = 1000;

/// `PUT /api/chat/rooms/{id}/topic`: what a channel's members (or, when
/// the team says so, its owners) write about it. What's left out stays;
/// an empty one clears it. Each change posts a system line. Answers the room.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatTopicSet {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub topic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub description: Option<String>,
}

/// One pinned message, in `GET /api/chat/rooms/{id}/pins` (#119).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatPin {
    pub message: ChatMessage,
    /// Who pinned it, and when.
    pub by: String,
    pub by_name: String,
    pub at: u64,
}

/// `GET /api/chat/rooms/{id}/pins`: the room's pins, the newest first,
/// as the reader sees the messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatPins {
    pub pins: Vec<ChatPin>,
}

/// The replies to a message, as one reader sees them (#106).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatThread {
    /// Replies not deleted, and when the newest was written (ms).
    pub replies: u32,
    pub last: u64,
    /// Who replied, the newest first, at most [`THREAD_REPLIERS`].
    pub repliers: Vec<ChatPerson>,
    /// The reader follows the thread. Always false to an agent.
    pub following: bool,
    /// The reader's mark in the thread (a room number), and the replies
    /// after it that aren't theirs (only while they follow), and how many
    /// of those mention them.
    pub read: i64,
    pub unread: u64,
    pub mentions: u64,
}

/// How many repliers a [`ChatThread`] names.
pub const THREAD_REPLIERS: usize = 5;

/// One emoji on a message, as the reader sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatReaction {
    pub emoji: String,
    /// All who reacted with it; `who` names the first [`MAX_REACTORS_SHOWN`].
    pub count: u32,
    /// How many of `count` are agents' (#632); the rest are people's. An
    /// older control leaves it out, and it reads as none.
    #[serde(default)]
    pub agents: u32,
    /// The reader has: a person's own reaction, or for an agent reading,
    /// its own (never the owner's, nor the agent's for the owner).
    pub mine: bool,
    pub who: Vec<ChatReactor>,
}

/// Where a message's `@machine` mention got to (#502), as control knows it:
/// what the machine's daemon said when it was told, and then whether the
/// machine's agent answered in the thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatMentionStatus {
    pub machine: String,
    /// What the machine was called when it was told.
    pub machine_name: String,
    /// The session the message named on the machine, as `@machine/session`
    /// spells it, or none for the machine itself. With `machine`, what tells
    /// one status line from another: a post can name two sessions of one
    /// machine (#875).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub for_session: Option<String>,
    pub state: ChatMentionState,
    /// The session it went to, when the daemon said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub session: Option<String>,
    /// The session the message named that the daemon couldn't find.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub asked: Option<String>,
    /// With `no_such_session`: the names it could have used (#576).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<String>>"))]
    pub names: Vec<String>,
    /// With `answered`: the number of the agent's reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reply: Option<i64>,
    /// With `dropped`: why (#613).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub why: Option<DropWhy>,
}

/// How far a [`ChatMentionStatus`] has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ChatMentionState {
    /// Control hasn't had the machine's daemon's answer yet (#419).
    Sending,
    /// A session took it (`session`), or the daemon didn't say which.
    Delivered,
    /// The session it named wasn't there (`asked`): it went to `session`.
    FellBack,
    /// No session took it: it waits in the machine's inbox. With `asked`
    /// (Arugula #1765): the chief of staff it named isn't running there; it
    /// is held for it, and its session gets it when it starts.
    Waiting,
    /// The session (`session`) has it queued, but its hooks aren't
    /// listening to take it (#571).
    Queued,
    /// The session it named (`asked`) is there, but its owner silenced
    /// mentions for it (#579): it waits in the machine's inbox.
    Silenced,
    /// The session it named isn't there (`asked`), or is more than one:
    /// no other session got it, and it waits in the inbox. `names` are the
    /// ones there are (#576).
    NoSuchSession,
    /// The machine is offline, or didn't answer.
    Offline,
    /// The machine's owner turned agent mentions off on it (`arugulad
    /// sharing agent-mentions off`): it refused the mention and kept
    /// nothing. Final: it isn't sent again when the machine connects.
    MentionsOff,
    /// The machine's agent replied in the thread (`reply`).
    Answered,
    /// Held by the loop guard (#575, Arugula #1621): an agent's post in a
    /// loop of agents waking each other, or past the thread's rate. It is
    /// kept, not dropped: told at its session's next wake, or when the
    /// thread's chief of staff releases the thread ([`agent_held`]).
    Chain,
    /// Held, and then the thread's loop was stopped (Arugula #1621,
    /// [`agent_held`]): never told. Final.
    Stopped,
    /// The session's turn that took it has started (#540): what only the
    /// receiving daemon knows. Like a typing indicator.
    Working,
    /// That turn has ended (#540). An agent's reply, `answered`, usually
    /// comes first and stays.
    Read,
    /// The session dropped it (#613): `why` says how. Final, like
    /// `answered`, which it never replaces.
    Dropped,
    /// The machine's agents can't read the room (#578): its owner was asked
    /// to let them. Delivered if they do; final if they said never.
    NotGranted,
}

/// Someone who reacted: an account, and the machine's agent if it was
/// the agent reacting for them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatReactor {
    pub account: String,
    pub name: String,
    pub agent: Option<ChatAgent>,
}

/// What a system line says after its author's name, for an agent to read:
/// `set the topic: ship friday`, `pinned message 12`.
pub fn system_text(s: &ChatSystem, text: &str) -> String {
    let at = s.target.map(|t| format!("message {t}")).unwrap_or_else(|| "a message".into());
    match s.kind.as_str() {
        "topic" if text.is_empty() => "cleared the topic".into(),
        "topic" => format!("set the topic: {text}"),
        "description" => "changed the description".into(),
        "pin" => format!("pinned {at}"),
        "unpin" => format!("unpinned {at}"),
        other => other.to_owned(),
    }
}

/// A room's pins for an agent to read, the newest pin first: `[12] Sam:
/// freeze starts friday (pinned by Jake)`.
pub fn pins_line(pins: &[ChatPin]) -> String {
    pins.iter()
        .map(|p| {
            let by = if p.by_name.is_empty() { "someone" } else { p.by_name.as_str() };
            let name = if p.message.name.is_empty() { "someone" } else { p.message.name.as_str() };
            format!("[{}] {name}: {} (pinned by {by})", p.message.seq, p.message.text)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A message's reactions in one line for an agent to read: `👍 2 (Sam,
/// Jake's agent on geek), 🎉 1 (you)`; empty when there are none. `mine` is
/// the reader's own, which is the agent's when an agent reads.
pub fn reactions_line(rs: &[ChatReaction]) -> String {
    rs.iter()
        .map(|c| {
            let mut who: Vec<String> = c
                .who
                .iter()
                .map(|w| {
                    let n = if w.name.is_empty() { "someone" } else { w.name.as_str() };
                    match &w.agent {
                        Some(a) => format!(
                            "{n}'s agent on {}",
                            if a.machine_name.is_empty() { "a machine" } else { &a.machine_name }
                        ),
                        None => n.to_owned(),
                    }
                })
                .collect();
            if c.mine {
                who.push("you".into());
            }
            format!("{} {} ({})", c.emoji, c.count, who.join(", "))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// How many reactors a [`ChatReaction`] names.
pub const MAX_REACTORS_SHOWN: usize = 20;

/// At most this many different emoji on one message.
pub const MAX_REACTIONS: usize = 20;

/// `POST`/`DELETE /api/chat/rooms/{id}/messages/{seq}/reactions` (and the
/// same under `/api/daemon/chat/` for an agent, see [`agent_reactions`]):
/// add the caller's reaction, or take it back. The emoji is the body of a
/// post and `?emoji=` of a delete. Both answer the message ([`ChatMessage`]),
/// and doing either twice is not an error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatReact {
    pub emoji: String,
}

/// `DELETE`'s query: [`ChatReact`] in the URL.
pub type ChatReactQuery = ChatReact;

/// `GET /api/chat/rooms/{id}/messages?after=N` (oldest first after N),
/// `?before=N` (the page before N), or neither (the newest page);
/// `limit` is at most 200.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChatMessagesQuery {
    #[serde(default)]
    pub after: Option<i64>,
    #[serde(default)]
    pub before: Option<i64>,
    #[serde(default)]
    pub limit: Option<u32>,
    /// Read the replies in the thread of this message instead of the
    /// room's list (#106); a reply's seq reads the thread it's in (#1763).
    #[serde(default)]
    pub thread: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatMessages {
    pub room: ChatRoom,
    /// Oldest first. With `thread`, its replies.
    pub messages: Vec<ChatMessage>,
    /// There are more in the direction asked.
    pub more: bool,
    /// With `thread`: the message that starts it, deleted or not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub parent: Option<ChatMessage>,
}

/// `POST /api/chat/teams/{team}/channels`: owners and editors make them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatNewChannel {
    pub name: String,
    /// Invite-only and out of the browser (#118); else public.
    #[serde(default)]
    pub private: bool,
    #[serde(default)]
    pub topic: String,
    /// Everyone who joins the team later joins it too.
    #[serde(default)]
    pub auto_join: bool,
}

/// `POST /api/chat/teams/{team}/dms`: the DM with a teammate, or (#117,
/// with `and`) with up to seven more, made the first time: the same people
/// again reopen it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatNewDm {
    pub with: String,
    #[serde(default)]
    pub and: Vec<String>,
}

/// The most people in one DM, the maker included (#117).
pub const DM_PEOPLE: usize = 8;

/// A public channel in the browser (#118).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatChannel {
    pub id: String,
    pub name: String,
    pub topic: String,
    /// How many of the team are in it.
    pub members: u64,
    /// The reader is one.
    pub joined: bool,
    pub archived: bool,
}

/// `GET /api/chat/teams/{team}/channels?q=`: the team's public channels
/// (a private one only shows to its members, in their rooms), by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatChannels {
    pub channels: Vec<ChatChannel>,
}

/// `POST /api/chat/rooms/{id}/members`: a channel's creator or its team's
/// owners add people of the team.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatAddMembers {
    pub accounts: Vec<String>,
}

/// `POST /api/chat/targets`: the thread about a pane or a session, or an
/// object (M196, `machine` empty), made the first time by someone who may
/// read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatOpenTarget {
    #[serde(default)]
    pub machine: String,
    pub kind: ChatTargetKind,
    pub target: String,
}

/// `PATCH /api/chat/rooms/{id}`: a channel renamed or archived, by its
/// team's owners; a DM renamed (`name`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatRoomChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub archived: Option<bool>,
}

/// `POST /api/chat/rooms/{id}/messages`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatPost {
    pub text: String,
    /// A pane the message is about: only one on a machine the poster may
    /// reach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub pane: Option<ChatPaneRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub quote: Option<String>,
    /// Files uploaded for this message (ids from `POST .../files`, #107):
    /// the poster's own, for this room, not attached before. A message may
    /// be only files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<Vec<String>>", optional))]
    pub files: Vec<String>,
    /// "Notify anyway" (#115): in a DM, push the other person though they
    /// have paused notifications. For this message only; anywhere else it
    /// does nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub notify_anyway: Option<bool>,
    /// In a thread (#647): who this wakes, chosen in the composer, in place
    /// of the agent it replies to. Agents the text names come too. Empty:
    /// nobody. Absent: as before this field. Ignored from an agent, and
    /// outside a thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub to: Option<Vec<ChatPostTarget>>,
    /// A reply in the thread of this message (#106): the number of a
    /// message of the room that is not itself a reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub parent: Option<i64>,
    /// With `parent`: also send it to the channel, as Slack's checkbox
    /// does. The room's list shows it too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub also: Option<bool>,
    /// An agent's post: the name of the session that wrote it (#429). Kept
    /// beside the agent, trimmed and cut short; a person's post ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub session: Option<String>,
    /// An agent's post: the id of its session's Claude Code conversation
    /// (Arugula #1563), kept, never shown. A board's lead isn't told its own
    /// post by it, whatever the session is called now. A person's post
    /// ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub conversation: Option<String>,
    /// An agent's post: the pane on its machine that wrote it (Arugula
    /// #1779), kept, never shown. Two blocks of one name on a machine are
    /// told apart by it: one's post in the other's thread is not the lead's
    /// own. A person's post ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub from_pane: Option<u32>,
    /// Its tags, in any room (Arugula #1536, #1582): who it's
    /// for, by id. An agent's are read from its text instead (`@<board>`,
    /// `@here`, `@channel`, `@cos`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<ChatTag>>"))]
    pub tags: Vec<ChatTag>,
    /// The poster's own name for this post (Arugula #2032), at most
    /// [`POST_KEY_MAX`] characters: sent again with the same key, by the
    /// same poster in the same room, it answers the post already made
    /// (`again`) instead of making another. A post whose answer was lost (a
    /// timeout) can be sent again safely.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub key: Option<String>,
    /// An agent's post as a log line (Arugula #2091): kept with `via`
    /// [`SYSTEM_VIA`], still its author's and agent's, so it's drawn small
    /// and centered, under who wrote it, and is never unread. The chief of
    /// staff's "Done alone" lines. A person's post ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub line: Option<bool>,
}

/// The longest [`ChatPost::key`].
pub const POST_KEY_MAX: usize = 64;

/// Why control pushed someone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum ChatPushWhy {
    Mention,
    Dm,
    /// One of the account's keyword alerts matched (#114).
    Keyword,
    /// A message in a room the person set to every message (#113).
    Message,
    /// A reply in a thread the person follows (#106).
    Thread,
    /// A machine's agents, told over its connection (#394): the account
    /// is `machine:<id>`.
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatPushed {
    pub account: String,
    pub why: ChatPushWhy,
}

/// A machine's word that reached nobody (#572): its agents can't read the
/// room, and `reads` are the rooms they do read that the poster also sees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatUnreachedWhy {
    pub word: String,
    pub machine_name: String,
    pub reads: Vec<String>,
}

/// What a post in a staff room (Arugula #1784) did with the people it
/// named: only the room's person and their agents read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatStaffReach {
    /// The room's person, by their login.
    pub person: String,
    /// The `@words` of `unreached` that named another person of the
    /// project: they can't read the room, so they weren't told.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<String>>"))]
    pub outside: Vec<String>,
    /// The `@word` that named the room's person, when the post pushed them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub notified: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatPosted {
    pub seq: i64,
    /// The accounts it mentions, and the agents (`machine:<id>`, M198).
    pub mentions: Vec<String>,
    /// `@words` that named nobody who sees the room.
    pub unreached: Vec<String>,
    /// Why, for an `unreached` word that names a machine of the team (#572).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unreached_why: Vec<ChatUnreachedWhy>,
    /// Whom control pushed (not those with the room open, muted, or pushed
    /// for it in the last minute).
    pub pushed: Vec<ChatPushed>,
    /// A comment on a native issue that's on GitHub (M205): what became
    /// of its copy there, as far as it's known when the post returns. A
    /// person's is `sending` then, and its end comes to them on the live
    /// stream ([`ChatLive::Github`], Arugula #584). `None` anywhere else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub github: Option<ChatToGithub>,
    /// Where each machine's agent mention in it has got to by now (#571):
    /// `sending` for one whose daemon hasn't answered. Empty for a post that
    /// mentions none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<ChatMentionStatus>>"))]
    pub mention_status: Vec<ChatMentionStatus>,
    /// The advice when an agent's top-level post mentioned nobody, pushed
    /// nobody and went to a room no session leads; `None` otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub nobody: Option<String>,
    /// In any room that tags (Arugula #1536, #1582): who it's for, as its
    /// tags resolved when it was posted; the message's own `reached` says
    /// whom the bus delivered it to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reached: Option<ChatReached>,
    /// Its tags as kept, by id: an agent's, read from its text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<ChatTag>>"))]
    pub tags: Vec<ChatTag>,
    /// In a staff room (Arugula #1784): whom its words named there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub staff: Option<ChatStaffReach>,
    /// A call's `last`, `ended` transcript batch (Arugula #1923): what to
    /// summarise it with, when there's a transcript. `None` anywhere else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub call_summary: Option<CallSummaryTicket>,
    /// The post was made before, by a send with the same `key` whose answer
    /// was lost (Arugula #2032): `seq` is that one's, and nobody was told
    /// again. Only `seq` and `mention_status` are said then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub again: bool,
    /// The thread it went in, by its first message's seq (Arugula #2411): a
    /// `parent` that named a reply is that reply's thread's first message.
    /// `None` for a post in the room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub parent: Option<i64>,
}

/// A comment on an exported native issue, on its way to GitHub (M205): a
/// person's is sent as them through one of their machines, and waits as a
/// draft when none can; an agent's is a draft that waits for its person.
/// A person's post answers while its send is out (`sending`), and the
/// send's end comes after, on the live stream ([`ChatLive::Github`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatToGithub {
    /// The draft (`dft_…`) that carries it.
    pub draft: String,
    /// Being sent now, through one of the person's machines: the end comes
    /// on the live stream (Arugula #584).
    #[serde(default)]
    pub sending: bool,
    /// On GitHub now.
    pub sent: bool,
    /// Its comment there, once sent.
    pub url: Option<String>,
    /// Why it isn't there yet.
    pub why: Option<String>,
}

/// `PATCH /api/chat/rooms/{id}/messages/{seq}`: the author's new text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatEdit {
    pub text: String,
}

/// `POST /api/chat/rooms/{id}/read`: read up to here (it only moves
/// forward).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatRead {
    pub seq: i64,
}

/// `POST /api/chat/rooms/{id}/grant-never`: the owner of `daemon` says its
/// agents are never to be asked to read this room (#578). What waited for
/// them is `not_granted` for good; a grant over the room undoes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatGrantNever {
    /// The machine's id.
    pub daemon: String,
}

/// `POST /api/chat/rooms/{id}/unread`: mark as unread from `seq`: the read
/// mark goes to just before it, backwards if need be (#116). The answer is
/// the room, as the reader now sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatUnread {
    pub seq: i64,
}

/// `PUT /api/chat/rooms/{id}/messages/{seq}/saved`: save the message for
/// later (again: it changes the reminder, and un-does "done"). `remind_at`
/// (ms since the epoch, in the future, at most [`SAVED_REMIND_MAX_MS`] away)
/// is when to push the reader once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatSave {
    #[serde(default)]
    pub remind_at: Option<u64>,
}

/// `PATCH .../saved`: mark a saved message done, or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatSavedDone {
    pub done: bool,
}

/// How far ahead a reminder may be set, and how many items one account
/// keeps (the oldest done ones go first).
pub const SAVED_REMIND_MAX_MS: u64 = 366 * 24 * 3_600_000;
pub const SAVED_MAX: usize = 500;

/// One saved message, with its room (the reader still sees it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatSavedItem {
    pub room: String,
    pub seq: i64,
    pub saved_at: u64,
    /// When it was marked done.
    pub done: Option<u64>,
    /// When it will push the reader (or did: `reminded`).
    pub remind_at: Option<u64>,
    pub reminded: bool,
    pub message: ChatMessage,
}

/// `GET /api/chat/saved`: the reader's saved messages in rooms they still
/// see, the ones to do newest saved first, then the done ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatSaved {
    pub items: Vec<ChatSavedItem>,
}

/// An agent a message is for (#647), as [`ChatThreadAgent`] names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatPostTarget {
    /// The machine's id, or a hosted session's `ses_` id.
    pub id: String,
    /// The session on the machine, when it has a name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub session: Option<String>,
}

/// `GET /api/chat/rooms/{id}/threads/{seq}/agents`: the agents in a thread
/// and what each is doing now (#645), for the strip at its top. Whoever sees
/// the room may ask. Control stores none of the live part: it asks each
/// machine's daemon, and what that shows is the owner's `agent_sessions`.
/// A page reads it when the thread opens and on events, never on a timer
/// (Arugula #2286), so control keeps the machines' answers a few seconds
/// and readers that ask at once share them. `?since=MS`
/// ([`ChatAgentsLiveQuery`]): no answer worked out before then.
pub fn chat_thread_agents(room: &str, seq: i64) -> String {
    format!("/api/chat/rooms/{room}/threads/{seq}/agents")
}

/// `GET /api/chat/rooms/{id}/agents/live`: the agents that posted in a
/// room lately and what each is doing now (Arugula #2185), for the dot on
/// an agent's message, in every kind of room. Whoever sees the room may
/// ask. Answers [`ChatThreadAgents`], newest poster first. Control asks
/// each machine's daemon as for a thread, but coalesces and keeps the
/// answer a few seconds per room, so many readers make one ask.
/// `?since=MS` ([`ChatLive::Agents`]' `at`): no answer worked out before
/// then. A page reads it when the room opens and on `agents` events, never
/// on a timer.
pub fn chat_room_agents_live(room: &str) -> String {
    format!("/api/chat/rooms/{room}/agents/live")
}

/// [`chat_room_agents_live`]'s query.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChatAgentsLiveQuery {
    /// No answer worked out before this (ms): [`ChatLive::Agents`]' `at`.
    #[serde(default)]
    pub since: Option<u64>,
}

/// [`chat_thread_agents`]' answer: oldest in the thread first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatThreadAgents {
    pub agents: Vec<ChatThreadAgent>,
}

/// What an agent in a thread is doing (#645).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ChatThreadAgentState {
    Working,
    /// Between turns, ready for the next prompt.
    Idle,
    NeedsYou,
    Offline,
    /// A hosted session that failed.
    Failed,
    /// A hosted session that was stopped.
    Stopped,
    /// Its machine answered without saying: an older daemon, a session it
    /// doesn't show, or one that has ended.
    Unknown,
}

/// One agent in a thread (#645): a session on someone's machine, or a hosted
/// session. Never its output, a tool's arguments or a path (aru-051).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatThreadAgent {
    /// The session's name, as its machine called it, or a hosted session's
    /// short id. Empty when a machine was told and no session has spoken.
    pub name: String,
    /// The machine's id, or a hosted session's `ses_` id.
    pub id: String,
    /// The machine's name, or the hosted box's.
    pub machine_name: String,
    /// The owner's account and name; a hosted session's asker.
    pub owner: String,
    pub owner_name: String,
    pub hosted: bool,
    pub state: ChatThreadAgentState,
    /// With the owner's `work`: what it was started on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub working_on: Option<String>,
    /// With the owner's `work`: the name of the tool it last ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub tool: Option<String>,
    /// The newest message of the thread it has taken in, or written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub read_seq: Option<i64>,
    /// Messages told to it that it hasn't taken in yet.
    pub waiting: u32,
    /// The agent a message goes to by default (#647): the thread's hosted
    /// session, else the agent first in it.
    pub lead: bool,
    /// A hosted session's ask that its own lead answers first (Arugula
    /// #1393, #1469): `state` is `needs_you`, and it waits on that agent,
    /// not on a person, until `until`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub with_lead: Option<crate::sessions::WithLead>,
}

/// `POST /api/chat/rooms/{id}/threads/{seq}/read`: read the thread up to
/// here (a room number; it only moves forward). Answers the thread's first
/// message, with its [`ChatThread`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatThreadRead {
    pub seq: i64,
}

/// `POST /api/chat/rooms/{id}/threads/{seq}/follow`: follow the thread, or
/// stop. Answers its first message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatFollow {
    pub following: bool,
}

/// One thread the reader follows, in [`ChatThreads`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatThreadItem {
    pub room: String,
    /// The message that starts it, with its [`ChatThread`].
    pub parent: ChatMessage,
    /// The newest reply, for the list's preview.
    pub latest: Option<ChatMessage>,
}

/// `GET /api/chat/threads`: the threads the reader follows in rooms they
/// see, the most recently active first (at most [`THREADS_LISTED`]), and
/// all their unread: the badge on the Threads view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatThreads {
    pub threads: Vec<ChatThreadItem>,
    pub unread: u64,
    pub mentions: u64,
}

/// The most threads one [`ChatThreads`] lists.
pub const THREADS_LISTED: usize = 100;

/// `POST /api/chat/rooms/{id}/mute`: no pushes from this room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatMute {
    pub muted: bool,
}

/// `GET`/`PUT /api/chat/keywords`: the words that notify this account as a
/// mention does (#114), lowercased, at most [`KEYWORDS_MAX`], each at most
/// [`KEYWORD_CHARS`] long.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatKeywords {
    pub words: Vec<String>,
}

pub const KEYWORDS_MAX: usize = 20;
pub const KEYWORD_CHARS: usize = 60;

/// `GET`/`PUT /api/chat/teams/{team}/settings`: what a team's owners
/// decide about its chat (#114). Anyone in the team reads it, for the
/// composer; only an owner sets it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatTeamSettings {
    /// `@channel` and `@here` are for owners only.
    pub broadcast_owners: bool,
    /// Only owners set a channel's topic (#119).
    #[serde(default)]
    pub topic_owners: bool,
}

/// How much of a room reaches the reader's pushes, and how its unread shows
/// (#113).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum NotifyLevel {
    /// Every message.
    All,
    /// The reader's mentions and DMs.
    #[default]
    Mentions,
    /// Nothing: what muting was.
    Nothing,
}

/// `POST /api/chat/rooms/{id}/level`: the reader's level for the room; none
/// is "use my default".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatLevel {
    pub level: Option<NotifyLevel>,
}

/// Quiet hours on some weekdays: from `from` to `to`, in minutes after
/// midnight in the account's time zone. A window that ends at or before it
/// starts runs past midnight, into the next day (its weekday is the day it
/// starts on).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct QuietHours {
    /// ISO weekdays: 1 Monday … 7 Sunday.
    pub days: Vec<u8>,
    pub from: u16,
    pub to: u16,
}

/// `GET /api/notify/prefs`: the account's notification settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NotifyPrefs {
    /// Levels for rooms with none of their own (#113).
    pub channels: NotifyLevel,
    pub dms: NotifyLevel,
    /// Replies in the threads the person follows (#106).
    pub threads: NotifyLevel,
    /// Snoozed until (ms since the epoch), while that's ahead.
    pub snooze_until: Option<u64>,
    /// IANA name; the schedule is read in it.
    pub tz: String,
    pub quiet: Vec<QuietHours>,
    /// Do not disturb holds back every push, not only chat's.
    pub all_notices: bool,
    /// Do not disturb is on now: snoozed, or inside quiet hours.
    pub paused: bool,
}

/// `POST /api/notify/prefs`: what's given changes, the rest stays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NotifySet {
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub channels: Option<NotifyLevel>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub dms: Option<NotifyLevel>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub threads: Option<NotifyLevel>,
    /// Snooze until this time (ms); 0 ends a snooze.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub snooze_until: Option<u64>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub tz: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub quiet: Option<Vec<QuietHours>>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub all_notices: Option<bool>,
}

/// `GET /api/chat/search?q=&team=`: words (each a phrase, `mea*` a
/// prefix) and filters (`in:#channel`, `from:@login`, `has:quote`), over
/// the rooms the reader sees, or one team's; newest first, at most 50.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChatSearchQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub team: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatHit {
    pub room: String,
    pub message: ChatMessage,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatFound {
    pub found: Vec<ChatHit>,
}

/// `POST /api/chat/live/open`: the room a page's stream has open (`None`:
/// none, or the page is hidden). Nobody is pushed for a room they have
/// open. A page with several chat blocks (#123) has several: `room` is the
/// first and `more` the rest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatOpen {
    pub stream: String,
    pub room: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub more: Option<Vec<String>>,
    /// The thread open beside the room (#106), by its first message's
    /// number: replies in it aren't pushed for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub thread: Option<i64>,
    /// The agents whose dots or thread strip the page shows, by room and
    /// machine (Arugula #2185, #2286): the stream hears [`ChatLive::Agents`]
    /// for those machines. Control keeps a pair only when the machine's
    /// agents posted or were told in the room lately; at most
    /// [`OPEN_AGENTS_MAX`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub agents: Option<Vec<ChatOpenAgent>>,
}

/// The most [`ChatOpen::agents`] a stream keeps.
pub const OPEN_AGENTS_MAX: usize = 32;

/// A machine whose agents' dots a page shows in a room ([`ChatOpen::agents`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatOpenAgent {
    pub room: String,
    pub machine: String,
}

/// How a person's presence shows to the teammates who see it: `active` (a
/// page of theirs is open and was used in the last 10 minutes), `away`
/// (open but idle, or set by hand) or `offline` (no page, or they chose to
/// appear so).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum PresenceState {
    Active,
    Away,
    Offline,
}

/// What a person chose for their own presence: `auto` (as their pages
/// say), `away` (shown away while a page is open) or `offline` (shown
/// offline always).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum PresenceMode {
    #[default]
    Auto,
    Away,
    Offline,
}

/// `POST /api/chat/presence`: a page's heartbeat, every 15 s while it's
/// open, and the answer is what it shows. `idle`: the page hasn't been
/// used for 10 minutes. `gone`: it's closing (sent as a beacon), so the
/// person shows offline now rather than when the beat goes stale. `mode`
/// sets their choice (absent: leave it). `machines`: whose online state
/// the page wants too (the machines its messages' agents are on).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatBeat {
    #[serde(default)]
    pub idle: bool,
    #[serde(default)]
    pub gone: bool,
    #[serde(default)]
    pub mode: Option<PresenceMode>,
    #[serde(default)]
    pub machines: Vec<String>,
}

/// One teammate's presence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatPresent {
    pub account: String,
    pub state: PresenceState,
}

/// Who's around, for one reader: themselves and everyone who shares a team
/// with them (nobody else is named, online or not), and the asked-for
/// machines they may see that are connected. Machines' agents show as
/// their machine, not as a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatPresence {
    /// The reader's own choice.
    pub mode: PresenceMode,
    pub people: Vec<ChatPresent>,
    pub machines_online: Vec<String>,
}

/// What `GET /api/chat/live` sends, one JSON object per event (no event
/// names). Every event but `hello` has an id, so `EventSource` resumes
/// with `Last-Event-ID` after a drop, on whichever of the platform's
/// machines it reaches; a stream that can't be resumed (it fell too far
/// behind, or missed more events than control keeps) gets `resync`: reload
/// the rooms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ChatLive {
    /// First, once per connection: this stream's id, for [`ChatOpen`].
    Hello {
        stream: String,
    },
    /// A new message: fetch it (`after`).
    Message {
        room: String,
        seq: i64,
    },
    /// A message was pinned or unpinned, or a pinned one deleted (#119):
    /// read the room's pins and the room again. (A topic changing is
    /// [`ChatLive::Room`].)
    Pinned {
        room: String,
    },
    /// A message was edited or deleted: fetch it again.
    Changed {
        room: String,
        seq: i64,
    },
    /// Reactions to a message were added or taken back (#104), or an agent
    /// mention's status moved (#502): fetch it again. No room list changes with it.
    Reacted {
        room: String,
        seq: i64,
    },
    /// A reply in a thread was written, edited, deleted or reacted to
    /// (#106): read the thread again (the replies after the newest it has,
    /// and the message at `parent`, whose summary moved). A reply also sent
    /// to the channel is announced as a [`Message`](Self::Message) too.
    Reply {
        room: String,
        parent: i64,
        seq: i64,
    },
    /// The reader's own mark in a thread moved (another of their pages), or
    /// they followed or unfollowed it.
    ThreadRead {
        room: String,
        parent: i64,
        seq: i64,
    },
    /// A room appeared, changed or went: reload the rooms.
    Room {
        room: String,
    },
    /// The reader's own read mark moved (another of their pages).
    Read {
        room: String,
        seq: i64,
    },
    /// What a room of kind `object` is on changed (M203: a native issue's
    /// title, body, state, labels or assignees): read it again. Sent to
    /// those who see the room; an object nobody has a thread on has none.
    Object {
        room: String,
        target: String,
    },
    /// An agent session whose card is in `room` changed (M257: a state,
    /// a question, an answer on its way, a turn's result): read it again
    /// (`arugula_control_wire::sessions::SESSION`). Sent to those who see
    /// the room.
    Session {
        room: String,
        ses: String,
    },
    /// Someone is typing in a room (#111): shown for [`TYPING_MS`] and
    /// never stored or replayed. Sent to the room's other readers.
    Typing {
        room: String,
        account: String,
        name: String,
    },
    /// The reader's sidebar changed (another of their pages; #120): fetch
    /// it again. Only they hear it.
    Sidebar {},
    /// The reader's pinned sessions changed (another of their pages;
    /// [`crate::session_pins`]): fetch them again. Only they hear it.
    Pins {},
    /// The reader's saved messages changed (#116: another of their pages
    /// saved, finished or removed one, or a reminder came due): read them
    /// again. Sent to that account only.
    Saved {},
    /// How a comment's send to GitHub ended (M205, Arugula #584): message
    /// `seq` of `room`, a native issue's thread, whose post answered
    /// `sending`. Sent to its author only.
    Github {
        room: String,
        seq: i64,
        github: ChatToGithub,
    },
    /// The reader's Inbox changed (Arugula #1430): its one `count` now, and
    /// by project (`Inbox::by_project`, Arugula #1433), and the ids of the
    /// items that came, went or changed (empty when it isn't known which):
    /// read `GET /api/inbox` again. Sent to that account only.
    Inbox {
        count: u32,
        #[serde(default)]
        by_project: std::collections::BTreeMap<String, u32>,
        #[serde(default)]
        changed: Vec<String>,
    },
    /// The reader's layout of `place` changed (Arugula #1496; another of
    /// their pages, or an agent of theirs): read it again
    /// ([`crate::layout::LAYOUT`]) unless the page has `rev` already. Sent
    /// to that account only.
    Layout {
        place: String,
        rev: u64,
    },
    /// Guided session `id` on `room`'s call changed (Arugula #2240): it
    /// started, moved or ended. Read it again
    /// ([`crate::guided::chat_room_guided_one`], with `after` the last
    /// entry the page has) unless the page has `rev` already. Sent to the
    /// room's readers.
    Guided {
        room: String,
        id: String,
        rev: u64,
    },
    /// What `machine`'s agents are doing changed (Arugula #2185): its
    /// daemon reported an agent block's state, a pane's asks or a chat
    /// turn at `at` (ms). Read [`chat_room_agents_live`] again, with
    /// `since` = `at`, for each room whose dots show it. Sent only to the
    /// streams whose page said it shows that machine's dots
    /// ([`ChatOpen::agents`]), in a room they see.
    Agents {
        machine: String,
        at: u64,
    },
    Resync {},
}

/// How long a typing ping shows, and the client's gap between pings.
pub const TYPING_MS: u64 = 6_000;
pub const TYPING_PING_MS: u64 = 3_000;

/// `POST /api/chat/rooms/{id}/typing`'s body, which may be left out (#111).
/// `warm` (M262): the composer's text asks `@arugula`, so the project's
/// agents box is woken now, before the message is sent. A page sends it
/// once per composing burst. `show` false: only that, not typing (a reply
/// thread's composer, whose typing nobody is shown).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatTyping {
    #[serde(default)]
    pub warm: bool,
    #[serde(default = "shown")]
    pub show: bool,
}

impl Default for ChatTyping {
    fn default() -> Self {
        ChatTyping { warm: false, show: true }
    }
}

fn shown() -> bool {
    true
}

/// What a daemon says of a thread's readers: for each pane or session it
/// names, the whole list, which replaces the last one control had.
///
/// `held`, on the last post of a send: every pane and session the machine
/// still has a list for (open, or closed and still remembered, read by
/// those who read it when it closed and still may). Control empties the list
/// of every other target it has for the machine, so only the machine's
/// owner reads those threads. Without it (older daemons) the targets not
/// named keep their lists.
///
/// `seq`: the post's place in the machine's order, higher for each post it
/// makes. Control ignores what a post says of a target whose list came in
/// a post with a higher one, so a post that arrives late can't undo a newer
/// one. Without it (older daemons) every post counts as it comes. At most
/// `i64::MAX`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChatReaders {
    #[serde(default)]
    pub targets: Vec<ChatReaderList>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<ChatTargetsHeld>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
}

/// The panes and sessions a machine has reader lists for, by id: see
/// [`ChatReaders`]. At most [`MAX_HELD`] of each.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChatTargetsHeld {
    #[serde(default)]
    pub panes: Vec<String>,
    #[serde(default)]
    pub sessions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChatReaderList {
    pub kind: ChatTargetKind,
    pub target: String,
    #[serde(default)]
    pub readers: Vec<ChatReader>,
}

/// One account that may read a thread, and from when (ms; its "from now"
/// floor, if it has one): it doesn't see messages from before. `watching`:
/// they watch the session (a viewer), so they read the thread and don't
/// post in it (Jake, 2026-10-19). An archive's members never post.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChatReader {
    pub account: String,
    #[serde(default)]
    pub from: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub watching: bool,
}

/// How many lists control was sent, and the highest post number it holds
/// for the machine ([`ChatReaders::seq`]). Higher than the post's own: some
/// of what it said was ignored as older, so the machine numbers its posts
/// above this and sends every list again (its clock went back). Older
/// controls leave it out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChatReadersStored {
    pub stored: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
}

/// A daemon says how far the session got with a mention it delivered
/// (`PUT`, #540): [`PutMentionState`], answered `{}`. Signed by the
/// machine; refused (404) unless the message has a status row for it.
pub const MENTION_STATE: &str = "/api/daemon/chat/mention-state";

/// What the session's turn that took a mention is doing (#540).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum MentionTurn {
    /// The turn has started.
    Working,
    /// The turn has ended.
    Read,
    /// The mention never got a turn, or its turn was cut off (#613).
    Dropped(DropWhy),
}

/// Why a mention was dropped (#613).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum DropWhy {
    /// The person pressed stop while it waited in the session's queue.
    Stopped,
    /// The session's process ended in the middle of its turn.
    Exited,
}

/// [`MENTION_STATE`]'s body: a mention (the message `seq` of `room`, for
/// the signing machine) and where its turn is. `session` is the name of the
/// session that took it, for the line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct PutMentionState {
    pub room: String,
    pub seq: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    pub state: MentionTurn,
}

/// The most lists in one [`ChatReaders`], and readers in one list.
pub const MAX_READER_TARGETS: usize = 500;
pub const MAX_READERS: usize = 500;
/// The most panes, and sessions, in one [`ChatTargetsHeld`].
pub const MAX_HELD: usize = 20_000;

// ---------------------------------------------------------------- agents

/// The rooms a machine's agents reach (`GET`, M198): every team channel,
/// DM and object thread its owner's live `threads.read` or `threads.post`
/// grants reach, [`AgentRooms`]. Signed by the machine; MCP's thread tools
/// call it, and the rest below.
pub const AGENT_ROOMS: &str = "/api/daemon/chat/rooms";

/// Searching the rooms an agent may read (`GET`, [`ChatSearchQuery`]),
/// answered [`ChatFound`].
pub const AGENT_SEARCH: &str = "/api/daemon/chat/search";

/// A room's messages as an agent reads them (`GET`,
/// [`AgentMessagesQuery`], answered [`AgentMessages`]), and an agent's
/// post there (`POST` a [`ChatPost`], answered [`ChatPosted`]). `room` is
/// a room's id, or an object's global id (`iss_…`, `fi_…`, `hw_…`) for its
/// thread, made the first time. `without_transcript` leaves a call's
/// transcript out of the page (Arugula #2128).
pub fn agent_messages(room: &str) -> String {
    format!("{AGENT_ROOMS}/{room}/messages")
}

/// The owner's staff room in `project` (Arugula #1275) as their agent
/// opens it (`POST`, no body, `threads.read` or `threads.post` over the
/// owner's DMs), made the first time, answered an [`AgentRoom`].
pub fn agent_staff_room(project: &str) -> String {
    format!("/api/daemon/chat/projects/{project}/staff")
}

/// A staff room's or an issue's thread's lead (Arugula #1439; `POST` a
/// [`LeadRoom`], `threads.read`): the calling session takes it, or it's
/// released. Answered an [`AgentRoom`].
pub fn agent_room_lead(room: &str) -> String {
    format!("{AGENT_ROOMS}/{room}/lead")
}

/// `POST` to [`agent_room_lead`]: the calling session (`session`, its name
/// on its machine) leads the room, or with `release` nobody does (the lead's
/// own machine's agents only, as a board's).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LeadRoom {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The id of the calling session's Claude Code conversation (Arugula
    /// #1575), as a board's lead sends it (#1563): the room's posts are told
    /// by it, whatever the session is called then, and the lead is gone when
    /// no pane holds it. Left out with `release`, or when it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    #[serde(default)]
    pub release: bool,
}

/// An agent's file uploads (`POST` the bytes, `?name=`, answered a
/// [`ChatFile`]) and, with `/{file}`, its downloads (#107).
pub fn agent_files(room: &str) -> String {
    format!("{AGENT_ROOMS}/{room}/files")
}

/// An agent's ticket for a file of any size (Arugula #2416): `POST` a
/// [`ChatUploadAsk`] (`threads.post`), answered a [`ChatUploadTicket`].
pub fn agent_file_tickets(room: &str) -> String {
    format!("{AGENT_ROOMS}/{room}/file-tickets")
}

/// An agent's reactions to message `seq` (`threads.post`): `POST` a
/// [`ChatReact`], or `DELETE` with `?emoji=`; answered the [`ChatMessage`].
pub fn agent_reactions(room: &str, seq: i64) -> String {
    format!("{AGENT_ROOMS}/{room}/messages/{seq}/reactions")
}

/// An agent's pin of message `seq` (`threads.post`): `PUT` pins it, `DELETE`
/// unpins; answered the [`ChatMessage`].
pub fn agent_pin(room: &str, seq: i64) -> String {
    format!("{AGENT_ROOMS}/{room}/messages/{seq}/pin")
}

/// An agent's word on the thread of `root` when the loop guard holds
/// agents' posts there (Arugula #1621, `threads.post`): `POST` a
/// [`ChatHeldAct`], answered a [`ChatHeld`].
pub fn agent_held(room: &str, root: i64) -> String {
    format!("{AGENT_ROOMS}/{room}/threads/{root}/held")
}

/// What to do with a thread's held posts (Arugula #1621).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatHeldAct {
    /// `true`: stop the loop. The held posts become `stopped`, and agents'
    /// posts in the thread wake no agent until a person posts there.
    /// `false`: release it. The held posts are told now, and the guard
    /// starts counting again.
    #[serde(default)]
    pub stop: bool,
}

/// What a [`ChatHeldAct`] did: how many held posts were told (`released`)
/// or stopped.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatHeld {
    pub released: u32,
    pub stopped: u32,
}

/// How a message's `mentions` names a machine's agents: `machine:` and the
/// machine's id. An `@` and the machine's name (`@geek`, `@geek's agent`)
/// mentions them where their `threads.read` grant reaches the room. Nobody is
/// pushed for it, and (#394) its machine's daemon is told, which hands it
/// to the session it's for; the agents also read it with
/// [`AgentMessagesQuery::mentions`].
pub const AGENT_MENTION: &str = "machine:";

/// [`AGENT_ROOMS`]' answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentRooms {
    pub rooms: Vec<AgentRoom>,
    /// What the machine's live agent grants reach, among what its owner
    /// reads now.
    pub reach: Vec<AgentReach>,
}

/// A room as a machine's agents see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentRoom {
    pub id: String,
    pub kind: ChatKind,
    /// A channel's or DM's team.
    pub team: Option<String>,
    /// A channel's name (without `#`), or an object thread's (`issue #12`).
    pub name: String,
    /// An object thread's global id, and its project.
    pub target: Option<String>,
    pub project: Option<String>,
    /// A DM's other person (the first, in a group DM).
    pub with: Option<ChatPerson>,
    /// A DM's other people (#117): a group DM has several.
    #[serde(default)]
    pub others: Vec<ChatPerson>,
    /// An invite-only channel (#118): only the owner's membership reaches
    /// it, so an agent sees it only when its owner is in.
    #[serde(default)]
    pub private: bool,
    /// The newest message's number, and the newest that mentions this
    /// machine's agents.
    pub last: i64,
    pub last_mention: Option<i64>,
    /// `threads.read`, `threads.post`.
    pub powers: Vec<String>,
    /// Whether its agents may post here now.
    pub writable: bool,
    /// A channel's topic and description (#119).
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub description: String,
    /// The owner's staff room (Arugula #1275).
    #[serde(default)]
    pub staff: bool,
    /// The session leading a staff room or an issue's thread (Arugula #1439).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<ChatRoomLead>,
    /// A character's room that isn't its home in its zone (Arugula #1914,
    /// aru-145): the home, where the zone's notes Doc is pinned and whose
    /// lead keeps the zone's doorbells and rituals. None for the home
    /// itself, and for any room that isn't a character's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<ChatRoomHome>,
}

/// A scope a machine's agent grants reach.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentReach {
    /// `project` (its issues and object threads; a team's default
    /// project, its channels too), `team` (its channels, Arugula #894)
    /// or `account` (the owner's DMs). A [`GrantScope`]'s kind.
    pub kind: String,
    pub id: String,
    /// The project's or team's name, or `your DMs`.
    pub name: String,
    /// `threads.read`, `threads.post`, `issues.write`.
    pub powers: Vec<String>,
}

/// What a machine's agent grant is over, as `POST /api/grants` takes it
/// and `GET /api/grants` lists it: `{"kind": "project", "id": …}`. The
/// wires that carry a scope to a daemon ([`AgentReach`],
/// [`AgentGrantAsk`](crate::forge::AgentGrantAsk)) keep its kind a
/// string, so a daemon from before `team` reads one as it reads any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GrantScope {
    /// A project: its issues, Docs, runs, boards and object threads.
    Project {
        id: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
    },
    /// A team (Arugula #894): its channels, for [`TEAM_POWERS`] only. A
    /// control from before team grants refuses one.
    Team {
        id: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
    },
    /// The owner's account: their DMs, or `cloud.drive`.
    Account {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        id: String,
    },
    /// A kind from a newer control than this side. Never sent.
    #[serde(other)]
    #[cfg_attr(feature = "schema", schemars(skip))]
    Other,
}

/// The powers a grant over a team gives: its channels' threads.
pub const TEAM_POWERS: [&str; 2] = ["threads.read", "threads.post"];

/// The sessions of a machine in a room that an agent may mention (`GET`,
/// [`MachineAgentsQuery`], answered [`MachineAgents`], #577).
/// `machine` is its name as in `@machine`. Refused unless the asking
/// machine reads `room` and `machine` hears it.
pub fn agent_machine_sessions(room: &str, machine: &str) -> String {
    format!("{AGENT_ROOMS}/{room}/agents/{machine}/sessions")
}

/// The agents in a thread, for an agent reading it (`GET`, answered
/// [`ChatThreadAgents`], #649). Refused unless the machine reads `room`.
pub fn agent_thread_agents(room: &str, seq: i64) -> String {
    format!("{AGENT_ROOMS}/{room}/threads/{seq}/agents")
}

/// [`agent_machine_sessions`]' query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MachineAgentsQuery {
    /// The asking session's name, so a machine asked about itself leaves it
    /// out (#575).
    #[serde(default)]
    pub from_session: Option<String>,
}

/// A machine's sessions an agent may mention in a room (#577).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MachineAgents {
    pub machine_name: String,
    /// The machine isn't on control's relay now, or didn't answer.
    #[serde(default)]
    pub offline: bool,
    /// False when its owner shows no session names.
    pub shared: bool,
    /// Newest active first, at most 20.
    pub sessions: Vec<crate::forge::MachineAgent>,
}

/// The replies to this machine's agents' posts that no session has read yet
/// (`GET`, answered [`AgentReplies`], #580): in the rooms the machine reads,
/// the last 7 days, at most [`REPLIES_MAX`], grouped by thread.
pub const AGENT_REPLIES: &str = "/api/daemon/chat/replies";

/// The most replies [`AGENT_REPLIES`] answers.
pub const REPLIES_MAX: usize = 50;

/// [`AGENT_REPLIES`]' answer: the threads, the one with the oldest unread
/// reply first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentReplies {
    pub threads: Vec<AgentReplyThread>,
}

/// One thread's unread replies (#580).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentReplyThread {
    pub room: String,
    pub room_name: String,
    /// The thread's first message.
    pub root: ChatMessage,
    /// The unread replies, oldest first, each with its mention status for
    /// this machine.
    pub replies: Vec<ChatMessage>,
}

/// A page of [`agent_messages`]: as [`ChatMessagesQuery`], and `mentions`
/// for only those that mention this machine's agents.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentMessagesQuery {
    #[serde(default)]
    pub after: Option<i64>,
    #[serde(default)]
    pub before: Option<i64>,
    #[serde(default)]
    pub limit: Option<u32>,
    #[serde(default)]
    pub mentions: bool,
    /// The replies in the thread of this message instead of the room's
    /// list (#106); a reply's seq reads the thread it's in (#1763).
    #[serde(default)]
    pub thread: Option<i64>,
    /// Leave out a call's transcript posts ([`TRANSCRIPT_VIA`], Arugula
    /// #2128): `limit` counts only the rest, so a call's talker reads the
    /// room's newest posts in one page however long the call has run. An
    /// older control ignores it; [`AgentMessages::without_transcript`] says
    /// whether it was done.
    #[serde(default)]
    pub without_transcript: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentMessages {
    pub room: AgentRoom,
    pub messages: Vec<ChatMessage>,
    pub more: bool,
    /// The room's pinned messages, the newest pin first (#119).
    #[serde(default)]
    pub pins: Vec<ChatPin>,
    /// With `thread`: the message that starts it.
    #[serde(default)]
    pub parent: Option<ChatMessage>,
    /// Control left the call's transcript out, as
    /// [`AgentMessagesQuery::without_transcript`] asked (Arugula #2128).
    /// `false` from a control that doesn't know to: the page may hold it.
    #[serde(default)]
    pub without_transcript: bool,
}

/// A signal's slug (Arugula #1538): a word a watcher matches on, so one
/// spelling: lowercase letters, digits, `_` and `-`, starting with a letter.
pub fn signal_check(s: &str) -> Result<(), String> {
    let ok = (1..=SIGNAL_MAX).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if ok {
        return Ok(());
    }
    Err(format!(
        "signal {s:?}: use a short slug like pr_ready: lowercase letters, digits, _ and -, starting with a letter, at most {SIGNAL_MAX} characters"
    ))
}

pub const SIGNAL_MAX: usize = 40;

#[cfg(test)]
mod tests {

    /// A talker's via names its character, and only that reads back.
    #[test]
    fn a_talkers_via_names_its_character() {
        use super::{talker_of, talker_via};
        assert_eq!(talker_via("chr_1"), "talker:chr_1");
        assert_eq!(talker_of(&talker_via("chr_1")), Some("chr_1"));
        for not in ["talker", "talker:", "talkers:chr_1", "summary", "github:talker:chr_1"] {
            assert_eq!(talker_of(not), None, "{not}");
        }
    }

    use super::GrantScope;
    use serde_json::json;

    /// A call's transcript batch goes as the daemon posts it (Arugula
    /// #1922): its lines by speaker and its pauses, tagged by `kind`, and
    /// `last` only when the transcriber leaves.
    #[test]
    fn a_transcript_batch_on_the_wire() {
        use super::{CallPause, CallSpeaker, CallTranscript, TranscriptItem, TranscriptLine};
        let jake = CallSpeaker { kind: "account".into(), id: "acc_j".into() };
        let batch = CallTranscript {
            lease: "cwk_1".into(),
            items: vec![
                TranscriptItem::Line(TranscriptLine {
                    speaker: jake.clone(),
                    name: "Jake".into(),
                    text: "Ship it Thursday.".into(),
                    at: 1000,
                    end: 2500,
                }),
                TranscriptItem::Paused(CallPause { by: jake, name: "Jake".into(), at: 3000 }),
            ],
            last: false,
            ended: false,
            key: None,
        };
        let v = serde_json::to_value(&batch).unwrap();
        assert_eq!(
            v,
            json!({ "lease": "cwk_1", "items": [
                { "kind": "line", "speaker": { "kind": "account", "id": "acc_j" }, "name": "Jake",
                  "text": "Ship it Thursday.", "at": 1000, "end": 2500 },
                { "kind": "paused", "by": { "kind": "account", "id": "acc_j" }, "name": "Jake", "at": 3000 },
            ] })
        );
        assert_eq!(serde_json::from_value::<CallTranscript>(v).unwrap(), batch);
        let last: CallTranscript = serde_json::from_value(json!({ "lease": "cwk_1", "last": true })).unwrap();
        assert!(last.last && !last.ended && last.items.is_empty() && last.key.is_none());
        // A keyed batch (Arugula #2152) says its key; one without stays as before.
        let keyed = CallTranscript { key: Some("k1".into()), ..batch };
        assert_eq!(serde_json::to_value(&keyed).unwrap()["key"], "k1");
    }

    /// A call's summary (Arugula #1923): its proposals go by kind, and its
    /// Markdown says what a page draws, under the same headings.
    #[test]
    fn a_call_summary_on_the_wire() {
        use super::{
            CallProposal, CallProposalAct, CallProposalKind, ChatCallSummary, ChatPosted, SummaryPoint, summary_text,
        };
        let s = ChatCallSummary {
            started_at: 1000,
            ended_at: 61_000,
            people: vec!["Ada".into(), "Bo".into()],
            decisions: vec![SummaryPoint { text: "Ship it Thursday.".into(), at: Some(2000), ..Default::default() }],
            questions: vec![SummaryPoint { text: "Who tells support?".into(), ..Default::default() }],
            proposals: vec![CallProposal {
                id: "p1".into(),
                kind: CallProposalKind::Issue,
                title: "Release notes for Thursday".into(),
                said_by: Some("Bo".into()),
                ..Default::default()
            }],
            ..Default::default()
        };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(
            v["proposals"][0],
            json!({ "id": "p1", "kind": "issue", "title": "Release notes for Thursday", "body": "", "said_by": "Bo" })
        );
        assert_eq!(serde_json::from_value::<ChatCallSummary>(v).unwrap(), s);
        assert_eq!(
            summary_text(&s),
            "**Call summary** · Ada, Bo\n\n**Decided**\n\n- Ship it Thursday.\n\n**Open questions**\n\n- Who tells support?\n\n**Proposed**\n\n- Issue: Release notes for Thursday"
        );
        let act: CallProposalAct = serde_json::from_value(json!({ "make": true })).unwrap();
        assert!(act.make && act.who.is_none());
        // An older control's answer to a batch reads with no ticket.
        let posted: ChatPosted =
            serde_json::from_value(json!({ "seq": 4, "mentions": [], "unreached": [], "pushed": [] })).unwrap();
        assert!(posted.call_summary.is_none());
    }

    /// What was done during a call (Arugula #2060) rides on its ticket, and
    /// a summary says what was there already and what was answered.
    #[test]
    fn a_call_summary_knows_what_was_done() {
        use super::{
            CallMade, CallMadeKind, CallProposal, CallProposalDone, CallProposalKind, CallSummaryTicket,
            ChatCallSummary, SummaryPoint, summary_text,
        };
        let t: CallSummaryTicket = serde_json::from_value(json!({ "ticket": "cst_1", "from": 1, "to": 2 })).unwrap();
        assert!(t.made.is_empty(), "an older control's ticket reads with nothing made");
        let filed = CallMade {
            kind: CallMadeKind::Issue,
            item: Some("#2058".into()),
            url: Some("/issues/iss_1".into()),
            title: "Play a tone when Chief joins".into(),
            by: "Chief".into(),
            at: 5000,
            ..Default::default()
        };
        let t = CallSummaryTicket { made: vec![filed.clone()], ..t };
        let v = serde_json::to_value(&t).unwrap();
        assert_eq!(
            v["made"][0],
            json!({ "kind": "issue", "item": "#2058", "url": "/issues/iss_1", "title": "Play a tone when Chief joins", "by": "Chief", "at": 5000 })
        );
        let s = ChatCallSummary {
            questions: vec![SummaryPoint {
                text: "How long a window?".into(),
                answered: Some(filed.clone()),
                ..Default::default()
            }],
            proposals: vec![CallProposal {
                id: "p1".into(),
                kind: CallProposalKind::Issue,
                title: "Play a tone".into(),
                done: Some(CallProposalDone {
                    made: true,
                    name: "Chief".into(),
                    at: 5000,
                    item: Some("#2058".into()),
                    url: Some("/issues/iss_1".into()),
                    already: true,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(serde_json::to_value(&s).unwrap()["proposals"][0]["done"]["already"], true);
        assert_eq!(
            summary_text(&s),
            "**Call summary**\n\n**Open questions**\n\n- How long a window? (answered: #2058)\n\n**Proposed**\n\n- Issue: Play a tone (filed as #2058)"
        );
    }

    /// What was tracked before a call (Arugula #2127) rides on its ticket
    /// apart from what it made; a summary says a proposal is already
    /// tracked, a question already asked on a row, and links a decision.
    #[test]
    fn a_call_summary_knows_what_was_tracked() {
        use super::{
            CallMade, CallMadeKind, CallProposal, CallProposalDone, CallProposalKind, CallSummaryTicket,
            ChatCallSummary, SummaryPoint, summary_text,
        };
        let t: CallSummaryTicket = serde_json::from_value(json!({ "ticket": "cst_1", "from": 1, "to": 2 })).unwrap();
        assert!(t.tracked.is_empty(), "an older control's ticket reads with nothing tracked");
        let spike = CallMade {
            kind: CallMadeKind::Issue,
            item: Some("#224".into()),
            url: Some("/issues/iss_224".into()),
            title: "Spike: freight gantries".into(),
            at: 900,
            closed: true,
            ..Default::default()
        };
        let asked = CallMade {
            kind: CallMadeKind::Ask,
            item: Some("#230".into()),
            url: Some("/boards/brd_1".into()),
            title: "Gantry drills on Fulgora too?".into(),
            at: 800,
            ..Default::default()
        };
        let t = CallSummaryTicket { tracked: vec![spike.clone(), asked.clone()], ..t };
        let v = serde_json::to_value(&t).unwrap();
        assert!(v.get("made").is_none());
        assert_eq!(v["tracked"][0]["closed"], true);
        assert!(v["tracked"][1].get("closed").is_none(), "an open one says nothing");
        assert_eq!(serde_json::from_value::<CallSummaryTicket>(v).unwrap(), t);
        let s = ChatCallSummary {
            decisions: vec![SummaryPoint {
                text: "Gantries stay their own mod.".into(),
                answered: Some(spike.clone()),
                ..Default::default()
            }],
            questions: vec![SummaryPoint {
                text: "Gantry drills on Fulgora?".into(),
                answered: Some(asked),
                ..Default::default()
            }],
            proposals: vec![CallProposal {
                id: "p1".into(),
                kind: CallProposalKind::Issue,
                title: "Research freight gantries".into(),
                done: Some(CallProposalDone {
                    made: true,
                    at: 900,
                    item: Some("#224".into()),
                    already: true,
                    tracked: true,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(serde_json::to_value(&s).unwrap()["proposals"][0]["done"]["tracked"], true);
        assert_eq!(
            summary_text(&s),
            "**Call summary**\n\n**Decided**\n\n- Gantries stay their own mod. (#224)\n\n**Open questions**\n\n- Gantry drills on Fulgora? (asked on #230)\n\n**Proposed**\n\n- Issue: Research freight gantries (already tracked: #224)"
        );
    }

    /// A post in the call's room by another agent (Arugula #2150) names its
    /// session, and a proposal it did says so by its seq; an older
    /// control's say neither.
    #[test]
    fn a_call_summary_knows_what_a_post_did() {
        use super::{CallMade, CallProposal, CallProposalDone, CallProposalKind, ChatCallSummary, summary_text};
        let m: CallMade = serde_json::from_value(json!({ "kind": "post", "seq": 82, "title": "t", "at": 1 })).unwrap();
        assert!(m.agent.is_none(), "an older control's post names no session");
        let m = CallMade { agent: Some("Lead · Freight gantries".into()), ..m };
        assert_eq!(serde_json::to_value(&m).unwrap()["agent"], "Lead · Freight gantries");
        let done = CallProposalDone { made: true, at: 1, already: true, seq: Some(82), ..Default::default() };
        let v = serde_json::to_value(&done).unwrap();
        assert!(v["seq"] == 82 && v.get("item").is_none(), "{v}");
        assert!(done.by_post(), "a post's mark may be made anyway");
        let filed = CallProposalDone { item: Some("#2058".into()), seq: None, ..done.clone() };
        assert!(!filed.by_post(), "an item's mark may not");
        let s = ChatCallSummary {
            proposals: vec![CallProposal {
                id: "p1".into(),
                kind: CallProposalKind::Issue,
                title: "Research the loader-to-bay joint".into(),
                done: Some(done),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(
            summary_text(&s),
            "**Call summary**\n\n**Proposed**\n\n- Issue: Research the loader-to-bay joint (done in this room)"
        );
    }

    /// Work several tracked issues cover between them (Arugula #2248): the
    /// mark names each, `item` first, and an older reader still sees the
    /// first; a tracked issue there only because the call named it says so.
    #[test]
    fn a_call_summary_marks_work_several_issues_cover() {
        use super::{
            CallItemLink, CallMade, CallProposal, CallProposalDone, CallProposalKind, ChatCallSummary, summary_text,
        };
        let m: CallMade =
            serde_json::from_value(json!({ "kind": "issue", "item": "#2108", "title": "t", "at": 1 })).unwrap();
        assert!(!m.named, "an older control names none");
        assert_eq!(serde_json::to_value(CallMade { named: true, ..m }).unwrap()["named"], true);
        let link = |n: &str| CallItemLink { item: n.into(), url: Some(format!("/issues/iss_{n}")) };
        let done = CallProposalDone {
            made: true,
            at: 1,
            item: Some("#2099".into()),
            already: true,
            tracked: true,
            also: vec![link("#2108"), link("#2110")],
            ..Default::default()
        };
        let v = serde_json::to_value(&done).unwrap();
        assert_eq!((&v["item"], &v["also"][1]["item"]), (&json!("#2099"), &json!("#2110")));
        assert!(!done.by_post());
        let one: CallProposalDone =
            serde_json::from_value(json!({ "made": true, "by": "", "name": "", "at": 1 })).unwrap();
        assert!(one.also.is_empty() && one.items().is_none());
        let p = |done: CallProposalDone| CallProposal {
            id: "p1".into(),
            kind: CallProposalKind::Issue,
            title: "Overview: stop hammering control".into(),
            done: Some(done),
            ..Default::default()
        };
        let s = ChatCallSummary { proposals: vec![p(done.clone())], ..Default::default() };
        assert_eq!(
            summary_text(&s),
            "**Call summary**\n\n**Proposed**\n\n- Issue: Overview: stop hammering control (already tracked: #2099, #2108, #2110)"
        );
        let s =
            ChatCallSummary { proposals: vec![p(CallProposalDone { tracked: false, ..done })], ..Default::default() };
        assert!(summary_text(&s).ends_with("(filed as #2099, #2108, #2110)"));
    }

    /// A to-do for one person on the call (Arugula #2133) goes by its kind,
    /// with its person's account, and a ticket says whether control takes
    /// one; an older control's says nothing.
    #[test]
    fn a_call_summary_proposes_a_to_do() {
        use super::{
            CallProposal, CallProposalDone, CallProposalKind, CallSummaryTicket, ChatCallSummary, summary_text,
        };
        let t: CallSummaryTicket = serde_json::from_value(json!({ "ticket": "cst_1", "from": 1, "to": 2 })).unwrap();
        assert!(!t.todos, "an older control takes none");
        let v = serde_json::to_value(CallSummaryTicket { todos: true, ..t }).unwrap();
        assert_eq!(v["todos"], true);
        let todo = CallProposal {
            id: "p1".into(),
            kind: CallProposalKind::Todo,
            title: "Share the design docs".into(),
            who: Some("Aaron".into()),
            person: Some("acct_a".into()),
            ..Default::default()
        };
        let v = serde_json::to_value(&todo).unwrap();
        assert_eq!((&v["kind"], &v["person"]), (&json!("todo"), &json!("acct_a")));
        assert_eq!(serde_json::from_value::<CallProposal>(v).unwrap(), todo);
        let done = CallProposalDone { made: true, already: true, ..Default::default() };
        let s = ChatCallSummary {
            proposals: vec![todo.clone(), CallProposal { id: "p2".into(), done: Some(done), ..todo }],
            ..Default::default()
        };
        assert_eq!(
            summary_text(&s),
            "**Call summary**\n\n**Proposed**\n\n- To-do for Aaron: Share the design docs\n- To-do for Aaron: Share the design docs (already a to-do)"
        );
    }

    /// Where a call's issues go and whether the reader may make one
    /// (Arugula #2067) are control's: an older control's summary reads with
    /// neither, and a machine's has neither to send.
    #[test]
    fn a_call_summary_says_where_its_issues_go() {
        use super::{CallProject, CallProposal, ChatCallSummary};
        let old: ChatCallSummary = serde_json::from_value(json!({
            "started_at": 1, "ended_at": 2,
            "proposals": [{ "id": "p1", "kind": "issue", "title": "A toggle" }],
        }))
        .unwrap();
        assert!(old.files_in.is_none() && old.proposals[0].makes.is_none());
        let v = serde_json::to_value(&old).unwrap();
        assert!(v.get("files_in").is_none() && v["proposals"][0].get("makes").is_none());
        let s = ChatCallSummary {
            files_in: Some(CallProject { id: "prj_1".into(), name: "Arugula".into() }),
            proposals: vec![CallProposal { makes: Some(false), ..old.proposals[0].clone() }],
            ..old
        };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["files_in"], json!({ "id": "prj_1", "name": "Arugula" }));
        assert_eq!(v["proposals"][0]["makes"], false);
        assert_eq!(serde_json::from_value::<ChatCallSummary>(v).unwrap(), s);
    }

    /// Tags go as the web types them (Arugula #1536): `kind`, `text`, and a
    /// board's id; a post and a message without them read as before, and a
    /// receipt says only what it has.
    #[test]
    fn tags_and_a_receipt_on_the_wire() {
        use super::{ChatPost, ChatReached, ChatTag};
        let post: ChatPost = serde_json::from_value(json!({
            "text": "@Design lift @here deploy at 5",
            "tags": [{ "kind": "board", "board": "brd_1", "text": "Design lift" }, { "kind": "here", "text": "here" }],
        }))
        .unwrap();
        assert_eq!(
            post.tags,
            [
                ChatTag::Board { board: "brd_1".into(), text: "Design lift".into() },
                ChatTag::Here { text: "here".into() }
            ]
        );
        let bare: ChatPost = serde_json::from_value(json!({ "text": "hi" })).unwrap();
        assert!(bare.tags.is_empty());
        assert!(!serde_json::to_value(&bare).unwrap().as_object().unwrap().contains_key("tags"));
        // Another person's chief of staff carries their account (Arugula
        // #1653); `@cos` goes and comes as it did.
        let cos: ChatPost = serde_json::from_value(json!({
            "text": "@jake/cos @cos",
            "tags": [{ "kind": "cos", "text": "jake/cos", "account": "acc_j" }, { "kind": "cos", "text": "cos" }],
        }))
        .unwrap();
        assert_eq!(
            cos.tags,
            [
                ChatTag::Cos { text: "jake/cos".into(), account: Some("acc_j".into()) },
                ChatTag::Cos { text: "cos".into(), account: None }
            ]
        );
        assert_eq!(serde_json::to_value(&cos.tags[1]).unwrap(), json!({ "kind": "cos", "text": "cos" }));
        // A character by its handle (Arugula #1905); `cos` is its twin.
        let chr: ChatTag = serde_json::from_value(
            json!({ "kind": "character", "text": "jake/cos", "handle": "cos", "account": "acc_j" }),
        )
        .unwrap();
        assert_eq!(chr.character(), cos.tags[0].character());
        assert_eq!(cos.tags[1].character(), Some(("cos", None)));
        assert_eq!(ChatTag::Here { text: "here".into() }.character(), None);
        let r = ChatReached { leads: vec!["brd_1".into()], all: Some(true), ..Default::default() };
        assert_eq!(serde_json::to_value(&r).unwrap(), json!({ "leads": ["brd_1"], "all": true }));
    }

    /// A team scope goes and comes back as it went; the scopes before it
    /// parse as they always came, and a kind from a newer control is
    /// [`GrantScope::Other`], not an error.
    #[test]
    fn a_team_scope_round_trips_and_older_scopes_still_parse() {
        let team = GrantScope::Team { id: "tm_1".into(), name: "Acme".into() };
        let v = serde_json::to_value(&team).unwrap();
        assert_eq!(v, json!({ "kind": "team", "id": "tm_1", "name": "Acme" }));
        assert_eq!(serde_json::from_value::<GrantScope>(v).unwrap(), team);
        let bare: GrantScope = serde_json::from_value(json!({ "kind": "team", "id": "tm_1" })).unwrap();
        assert_eq!(bare, GrantScope::Team { id: "tm_1".into(), name: String::new() });

        let project: GrantScope =
            serde_json::from_value(json!({ "kind": "project", "id": "prj_2", "name": "Acme" })).unwrap();
        assert_eq!(project, GrantScope::Project { id: "prj_2".into(), name: "Acme".into() });
        let dms: GrantScope = serde_json::from_value(json!({ "kind": "account" })).unwrap();
        assert_eq!(serde_json::to_value(&dms).unwrap(), json!({ "kind": "account" }), "as the CLI sends it");
        let listed: GrantScope = serde_json::from_value(json!({ "kind": "account", "id": "a1" })).unwrap();
        assert_eq!(listed, GrantScope::Account { id: "a1".into() });
        let newer: GrantScope = serde_json::from_value(json!({ "kind": "org", "id": "o1" })).unwrap();
        assert_eq!(newer, GrantScope::Other);
    }
}
