//! The machine's sharing settings (native #205): what its owner lets
//! people without a way in of their own do here. **Guest SSH
//! access**: the owner may invite a guest with only OpenSSH to a pane
//! (M65, *Invite over ssh…*, `arugula share --guest`). It was the
//! `guest-ssh` Labs flag; it is off until the owner turns it on.
//!
//! They live in one file in the state dir, `sharing.json`:
//!
//! ```json
//! { "guest_ssh": true }
//! ```
//!
//! - **Only the owner sets them.** The web client's *Guest SSH access…*
//!   in the machine's settings (the `sharing.set` operation, the owner in
//!   person) or `arugulad sharing guest-ssh on` on the machine. Control
//!   never writes this file, so nothing it pushes opens a way in, as the
//!   flag was local-only (#347).
//! - **Reads are never cached**, as the flags' aren't: a change counts at
//!   once, whoever made it.
//! - **A write keeps what it doesn't know**, as `flags.json`'s does.
//! - **A machine that had the flag keeps it.** Until this file names
//!   `guest_ssh`, the setting is what `flags.json` said of `guest-ssh` (by
//!   name, or `labs`, which was every flag); [`migrate`] writes that here
//!   once (at the daemon's start, and before `arugulad flags` changes the
//!   flags file), so a later change there doesn't move it.

use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::flags;

/// The file in the state dir that holds the sharing settings.
pub const FILE: &str = "sharing.json";

/// The Labs flag Guest SSH access was, read once to keep a machine's
/// choice ([`migrate`]).
pub const OLD_FLAG: &str = "guest-ssh";

/// What a request to make a guest invite is told where Guest SSH access is
/// off: the machine is the daemon that answered.
pub const GUEST_SSH_OFF: &str = "Guest SSH access is off on this machine: its owner turns it on in the machine menu's Guest SSH access…, or with `arugulad sharing guest-ssh on` there";

/// `GET /api/sharing` (the `sharing.get` operation), and what `sharing.set`
/// answers: the machine's sharing settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Sharing {
    /// Guest SSH access: its owner may invite a guest to a pane over plain
    /// ssh. Off by default.
    #[serde(default)]
    pub guest_ssh: bool,
    /// Agent mentions (Arugula #394): teammates' messages in a thread
    /// reach this machine's agents (`@<machine>`, or a reply to one of
    /// them). On by default; the owner turns it off here.
    #[serde(default = "yes")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub agent_mentions: bool,
    /// What teammates and their agents may learn of this machine's sessions
    /// (#577). `work` by default, since a thread's strip shows it (Jake,
    /// 2026-11-03, aru-133).
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<AgentListing>", optional))]
    pub agent_sessions: AgentListing,
    /// Agents may send feedback to Arugula (Arugula #1216): this machine's
    /// agents' `feedback` tool and their `arugula feedback`. On by default;
    /// off (here, or `ARUGULA_FEEDBACK=off`), agents get no tool and their
    /// sends are refused. People may still send.
    #[serde(default = "yes")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub agent_feedback: bool,
    /// The chief of staff acts alone (Arugula #1771): closes the agents its
    /// own cards started, reads any pane here and reruns failed checks with
    /// no card, within its daily budget, each logged in the staff room. On
    /// by default; off pauses it, and it asks with a card again.
    #[serde(default = "yes")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub chief_alone: bool,
    /// Whether this build has guest ssh. A build without Labs keeps the
    /// setting, and nothing follows. Absent: it has.
    #[serde(default = "yes")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub built: bool,
}

fn yes() -> bool {
    true
}

/// What teammates and their agents may learn of this machine's sessions
/// (#577): when an agent asks which ones it can `@machine/name`, and in the
/// strip at the top of a thread (#646). Only with agent mentions on; off,
/// they learn nothing whatever this says.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum AgentListing {
    /// No session is named to them.
    None,
    /// Each session's name, tab, how recently it was active and whether
    /// it's working.
    Names,
    /// Also what each works on (the issue it was started on) and the name of
    /// the tool it last ran. Never output, a tool's arguments or a path.
    #[default]
    Work,
}

impl AgentListing {
    /// The word `sharing.json` and `arugulad sharing` use.
    pub fn word(self) -> &'static str {
        match self {
            AgentListing::None => "none",
            AgentListing::Names => "names",
            AgentListing::Work => "work",
        }
    }

    pub fn from_word(w: &str) -> Option<Self> {
        match w {
            "none" => Some(AgentListing::None),
            "names" => Some(AgentListing::Names),
            "work" => Some(AgentListing::Work),
            _ => None,
        }
    }
}

/// `PUT /api/sharing` (the `sharing.set` operation): the settings to
/// change; one left out stays as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SharingSetRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub guest_ssh: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub agent_mentions: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub agent_sessions: Option<AgentListing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub agent_feedback: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub chief_alone: Option<bool>,
}

/// `GET /api/remote-sessions` (the `remote_sessions.list` operation,
/// Arugula #1094): who reached this machine through control, from its own
/// log (`remote-sessions.jsonl` in the state dir, aru-141), and whether they
/// may type here now. The owner's alone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RemoteSessions {
    /// [`remote_input`]: whether people who come through control may type.
    pub remote_input: bool,
    /// The newest first, at most [`REMOTE_SESSIONS_SHOWN`].
    pub sessions: Vec<RemoteSession>,
}

/// How many sessions `GET /api/remote-sessions` gives, the newest.
pub const REMOTE_SESSIONS_SHOWN: usize = 100;

/// One remote session: a channel's open paired with its close.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RemoteSession {
    /// The account, as control named it.
    pub account: String,
    /// Its login, to show.
    pub name: String,
    /// What it could do: `owner`, `editor`, `viewer` or `guest`, or
    /// `device` for a channel opened with a device key.
    pub role: String,
    /// `relay` (through control) or `direct`.
    pub path: String,
    /// How it got in: `token`, `device`, `window` (a token from one of the
    /// machine's own windows) or `link` (a read-only link's key).
    pub by: String,
    /// A token's sign-in, by the short id the account's list of sign-ins
    /// shows, when the token named one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub sid: Option<String>,
    /// How that sign-in came in: `browser`, `cli`, `app` (the desktop
    /// app's window), `phone`, or `other`, when the token said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub via: Option<String>,
    /// When it opened, in ms since the epoch.
    pub opened_ms: u64,
    /// When it closed, in ms since the epoch. Absent while it's open, and
    /// when the daemon stopped before it could write the close.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub closed_ms: Option<u64>,
    /// Still open now.
    pub open: bool,
}

/// The file as it is: empty if there's none, or it doesn't parse (logged
/// by nobody: the next write replaces it).
fn doc(dir: &Path) -> Map<String, Value> {
    match fs::read_to_string(dir.join(FILE)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// Whether Guest SSH access is on in `state_dir`: the file's word, else
/// the old flag's, else off. Read on every call; it writes nothing.
pub fn guest_ssh(state_dir: &Path) -> bool {
    doc(state_dir)
        .get("guest_ssh")
        .and_then(Value::as_bool)
        .or_else(|| flags::said_here(state_dir, OLD_FLAG))
        .unwrap_or(false)
}

/// Whether teammates' messages in a thread reach this machine's agents
/// (Arugula #394): on unless the file says `agent_mentions: false`.
pub fn agent_mentions(state_dir: &Path) -> bool {
    doc(state_dir).get("agent_mentions").and_then(Value::as_bool).unwrap_or(true)
}

/// Whether the chief of staff acts alone here (Arugula #1771): on unless
/// the file says `chief_alone: false`, its person's pause.
pub fn chief_alone(state_dir: &Path) -> bool {
    doc(state_dir).get("chief_alone").and_then(Value::as_bool).unwrap_or(true)
}

/// Whether this machine's agents may send feedback to Arugula (Arugula
/// #1216), as the file says: on unless it says `agent_feedback: false`.
/// `arugula_proto::feedback::agents_may` adds `ARUGULA_FEEDBACK`.
pub fn agent_feedback(state_dir: &Path) -> bool {
    doc(state_dir).get("agent_feedback").and_then(Value::as_bool).unwrap_or(true)
}

/// What teammates and their agents may learn of this machine's sessions
/// (#577): the file's word, else the default. A word it doesn't know is
/// names, the middle way, so a typo neither opens nor closes it.
pub fn agent_sessions(state_dir: &Path) -> AgentListing {
    match doc(state_dir).get("agent_sessions") {
        None => AgentListing::default(),
        Some(w) => w.as_str().and_then(AgentListing::from_word).unwrap_or(AgentListing::Names),
    }
}

/// What agents may learn of a machine's sessions, with the owner's two
/// switches together (#576, #577): nothing when mentions are off.
pub fn sessions_shown(state_dir: &Path) -> AgentListing {
    if agent_mentions(state_dir) { agent_sessions(state_dir) } else { AgentListing::None }
}

/// Whether people reaching this machine through control with a machine
/// token (aru-141) may type and act here: on unless the file says
/// `remote_input: false`. Off, every such channel is a viewer's, whatever
/// is shared with them, and so are other people's devices'; the machine's
/// owner still watches every session on it (Arugula #1210). Not held to
/// it: the devices of the account whose root this machine pinned when it
/// joined (`e2e.rs`, `own_device`), read-only links, and the tailnet. Only
/// `arugulad sharing remote-input` on the machine sets it: it isn't in
/// [`SharingSetRequest`], so nothing that comes through control can turn
/// it back on.
pub fn remote_input(state_dir: &Path) -> bool {
    remote_input_said(state_dir).unwrap_or(true)
}

/// Where remote input is turned back on, for every refusal it causes
/// (Arugula #1849): it's set only on the machine, and the web shows it.
pub const REMOTE_INPUT_FIX: &str = "its owner turns it on with `arugulad sharing remote-input on` on the machine; Settings › Machines shows whether it's on";

/// A "you're watching" refusal, `why`, with why and how to change it
/// when it's remote input off (`input_off`) that holds them to watching.
pub fn watching(why: &str, input_off: bool) -> String {
    if input_off { format!("{why}: remote input is off on this machine; {REMOTE_INPUT_FIX}") } else { why.to_owned() }
}

/// A refusal because remote input is off here: `what` is refused, then
/// how to turn it on.
pub fn remote_input_off(what: &str) -> String {
    format!("remote input is off on this machine, so {what}: {REMOTE_INPUT_FIX}")
}

/// What the file says of [`remote_input`], if it says anything: an
/// answer someone gave, or `arugulad sharing remote-input`.
pub fn remote_input_said(state_dir: &Path) -> Option<bool> {
    doc(state_dir).get("remote_input").and_then(Value::as_bool)
}

/// What a finished join, or a move into a team, sets [`remote_input`] to
/// when nobody said as it joined (Arugula issue
/// iss_d8ce0c357cf0902c51dec39378ef7a1b): nothing on a machine whose owner
/// already said; nothing on the account's own machine either, so it stays
/// on and its owner types from their phone; off on a team's, where
/// teammates watch until the owner turns it on here. `None`: leave the
/// file alone.
pub fn joined_sets(said: Option<bool>, team: bool) -> Option<bool> {
    (said.is_none() && team).then_some(false)
}

/// Turns remote input on or off, keeping the rest of the file.
pub fn set_remote_input(state_dir: &Path, on: bool) -> io::Result<()> {
    set(state_dir, "remote_input", on)
}

/// Turns Guest SSH access on or off, keeping the rest of the file.
pub fn set_guest_ssh(state_dir: &Path, on: bool) -> io::Result<()> {
    set(state_dir, "guest_ssh", on)
}

/// Turns agent mentions on or off, keeping the rest of the file.
pub fn set_agent_mentions(state_dir: &Path, on: bool) -> io::Result<()> {
    set(state_dir, "agent_mentions", on)
}

/// Lets this machine's agents send feedback, or not, keeping the rest of
/// the file.
pub fn set_agent_feedback(state_dir: &Path, on: bool) -> io::Result<()> {
    set(state_dir, "agent_feedback", on)
}

/// Lets the chief of staff act alone, or pauses it, keeping the rest of
/// the file (Arugula #1771).
pub fn set_chief_alone(state_dir: &Path, on: bool) -> io::Result<()> {
    set(state_dir, "chief_alone", on)
}

/// Sets what agents may learn of the machine's sessions, keeping the rest
/// of the file (#577).
pub fn set_agent_sessions(state_dir: &Path, what: AgentListing) -> io::Result<()> {
    write(state_dir, "agent_sessions", Value::String(what.word().into()))
}

fn set(state_dir: &Path, key: &str, on: bool) -> io::Result<()> {
    write(state_dir, key, Value::Bool(on))
}

fn write(state_dir: &Path, key: &str, v: Value) -> io::Result<()> {
    let mut m = doc(state_dir);
    m.insert(key.into(), v);
    let mut text = serde_json::to_string_pretty(&Value::Object(m)).expect("a JSON object serializes");
    text.push('\n');
    flags::write_atomic(&state_dir.join(FILE), text.as_bytes())
}

/// Keeps what the `guest-ssh` flag said here, once: where this file doesn't
/// name `guest_ssh` and `flags.json` said something of it, that is written
/// here. `true` if it wrote.
pub fn migrate(state_dir: &Path) -> io::Result<bool> {
    if doc(state_dir).contains_key("guest_ssh") {
        return Ok(false);
    }
    match flags::said_here(state_dir, OLD_FLAG) {
        Some(on) => set_guest_ssh(state_dir, on).map(|()| true),
        None => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("arugula-sharing-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Arugula #1849: a refusal remote input causes names the command and
    /// where Settings shows it; a watcher's for any other reason doesn't.
    #[test]
    fn remote_input_refusals_say_how_to_turn_it_on() {
        let fix = "`arugulad sharing remote-input on`";
        for said in [remote_input_off("nothing starts here"), watching("you're watching this session", true)] {
            assert!(said.contains("remote input is off") && said.contains(fix), "{said}");
            assert!(said.contains("Settings › Machines"), "{said}");
        }
        assert_eq!(watching("you're watching this session", false), "you're watching this session");
    }

    /// A `sharing.json` a release wrote reads the same.
    #[test]
    fn release_sharing_loads() {
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/stored/sharing.json");
        let d = dir("release");
        fs::copy(&fixture, d.join(FILE)).unwrap();
        assert!(guest_ssh(&d) && agent_mentions(&d));
        assert_eq!(agent_sessions(&d), AgentListing::Names);
        let text = fs::read_to_string(&fixture).unwrap();
        let s: Sharing = serde_json::from_str(&text).unwrap();
        assert_eq!((s.guest_ssh, s.agent_mentions, s.agent_sessions), (true, true, AgentListing::Names));
        fs::remove_dir_all(&d).unwrap();
    }

    /// A join nobody answered leaves the account's own machine on and
    /// turns a team's off; whatever the owner said before stands.
    #[test]
    fn an_unanswered_join_is_on_for_the_account_and_off_for_a_team() {
        assert_eq!(joined_sets(None, false), None, "the account's own: on, as unsaid");
        assert_eq!(joined_sets(None, true), Some(false), "a team's: off");
        for team in [false, true] {
            for said in [false, true] {
                assert_eq!(joined_sets(Some(said), team), None, "said before: as it was");
            }
        }
        let d = dir("said");
        assert_eq!((remote_input_said(&d), remote_input(&d)), (None, true));
        set_remote_input(&d, false).unwrap();
        assert_eq!((remote_input_said(&d), remote_input(&d)), (Some(false), false));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn guest_ssh_is_off_until_the_owner_turns_it_on() {
        let d = dir("default");
        assert!(!guest_ssh(&d));
        assert!(!migrate(&d).unwrap() && !d.join(FILE).exists());
        set_guest_ssh(&d, true).unwrap();
        assert!(guest_ssh(&d));
        set_guest_ssh(&d, false).unwrap();
        assert!(!guest_ssh(&d));
        fs::remove_dir_all(&d).unwrap();
    }

    /// A machine that had the `guest-ssh` flag on (by name, or `labs`)
    /// keeps it on; once written here, the flags file no longer counts.
    #[test]
    fn the_old_flag_is_read_once() {
        for (old, on) in [
            (r#"{"flags":{"guest-ssh":true}}"#, true),
            (r#"{"flags":{"labs":true}}"#, true),
            (r#"{"flags":{"labs":true,"guest-ssh":false}}"#, false),
        ] {
            let d = dir("migrate");
            fs::write(d.join(flags::FILE), old).unwrap();
            assert_eq!(guest_ssh(&d), on, "{old}");
            assert!(migrate(&d).unwrap() && !migrate(&d).unwrap());
            fs::write(d.join(flags::FILE), r#"{"flags":{}}"#).unwrap();
            assert_eq!(guest_ssh(&d), on, "{old}, after the flags file changed");
            fs::remove_dir_all(&d).unwrap();
        }
    }

    /// Control's word on the old flag never counts.
    #[test]
    fn control_has_no_say() {
        let d = dir("control");
        let pushed =
            flags::Pushed { account: [(OLD_FLAG.to_owned(), true)].into(), team: [(OLD_FLAG.to_owned(), true)].into() };
        flags::write_control(&d, &pushed).unwrap();
        assert!(!guest_ssh(&d) && !migrate(&d).unwrap());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn agent_sessions_are_work_until_the_owner_says_otherwise() {
        let d = dir("sessions");
        assert_eq!(agent_sessions(&d), AgentListing::Work);
        for what in [AgentListing::Work, AgentListing::None, AgentListing::Names] {
            set_agent_sessions(&d, what).unwrap();
            assert_eq!(agent_sessions(&d), what);
        }
        // Another key's write keeps it, an owner's own choice stays, and a
        // word it doesn't know is names.
        set_agent_sessions(&d, AgentListing::Work).unwrap();
        set_agent_mentions(&d, false).unwrap();
        assert_eq!(agent_sessions(&d), AgentListing::Work);
        assert_eq!(sessions_shown(&d), AgentListing::None, "mentions off shows nothing");
        std::fs::write(d.join(FILE), r#"{"agent_sessions": "everything"}"#).unwrap();
        assert_eq!(agent_sessions(&d), AgentListing::Names);
    }

    #[test]
    fn agent_mentions_are_on_until_the_owner_turns_them_off() {
        let d = dir("mentions");
        assert!(agent_mentions(&d));
        set_agent_mentions(&d, false).unwrap();
        assert!(!agent_mentions(&d) && !guest_ssh(&d));
        set_agent_mentions(&d, true).unwrap();
        assert!(agent_mentions(&d));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_chief_of_staff_acts_alone_until_its_person_pauses_it() {
        let d = dir("chief");
        assert!(chief_alone(&d));
        set_chief_alone(&d, false).unwrap();
        assert!(!chief_alone(&d) && agent_feedback(&d));
        set_chief_alone(&d, true).unwrap();
        assert!(chief_alone(&d));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn agent_feedback_is_on_until_the_owner_turns_it_off() {
        let d = dir("feedback");
        assert!(agent_feedback(&d));
        set_agent_feedback(&d, false).unwrap();
        assert!(!agent_feedback(&d) && agent_mentions(&d));
        set_agent_feedback(&d, true).unwrap();
        assert!(agent_feedback(&d));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_write_keeps_what_it_doesnt_know() {
        let d = dir("keep");
        fs::write(d.join(FILE), r#"{"later":1}"#).unwrap();
        set_guest_ssh(&d, true).unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(d.join(FILE)).unwrap()).unwrap();
        assert_eq!(v["later"], 1);
        assert_eq!(v["guest_ssh"], true);
        fs::remove_dir_all(&d).unwrap();
    }
}
