//! What survives the daemon: the layout, and each pane's output and
//! terminal state.
//!
//! ```text
//! $XDG_STATE_HOME/arugula/          0700
//!   layout.json                       sessions, tabs, splits, pane details,
//!                                     machines
//!   blocks/<id>/                      every block type (terminals: below)
//!     seg-<offset>.log                raw output; the name is the stream
//!                                     offset of its first byte
//!     index                           "<offset> resize <cols> <rows>",
//!                                     "<offset> restore <unix ms>"
//!     checkpoint                      "offset <n>\n" + engine checkpoint
//!     exec.json                       a VM pane's session on its machine
//!   closed/<id>-<unix ms>/            a closed pane's directory, a while
//!   events.jsonl                      panes opening, exiting and closing,
//!   events.1.jsonl                    and machines coming and going (#1035):
//!                                     one JSON line each, the newest file
//!                                     moved aside at 1 MB
//! ```
//!
//! The log is the truth. A checkpoint is a cache of the terminal at some
//! log offset, so a restore replays only the log after it; one that can't be
//! used is ignored and the log tail is replayed instead.
//!
//! Scrollback holds secrets (pasted tokens), so everything is private to the
//! user and bounded by retention.

use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use arugula_core::Mux;
use arugula_proto::{BlockType, Machine, MachineId, PaneId, Policy, SessionId, api::HistoryKind};
use serde::{Deserialize, Serialize};

pub const LAYOUT_VERSION: u32 = 1;
const SEGMENT_BYTES: u64 = 4 * 1024 * 1024;
pub const RETAIN_BYTES: u64 = 256 * 1024 * 1024;
/// How big `events.jsonl` grows before it's moved aside to
/// `events.1.jsonl` (the one before is dropped): about 10,000 events.
pub const SYSTEM_EVENTS_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub version: u32,
    pub saved_at_ms: u64,
    pub mux: Mux,
    pub panes: BTreeMap<PaneId, PaneMeta>,
    #[serde(default)]
    pub machines: BTreeMap<MachineId, Machine>,
    /// Machine ids aren't reused: a sprite named after a deleted machine
    /// could still be on its way out.
    #[serde(default)]
    pub next_machine: MachineId,
}

/// Panes and sessions that closed, kept so a share taken away later still
/// reaches who may read their threads in control's chat. Each keeps who
/// read it when it closed, by principal id with the time their reading
/// starts, and when it closed (ms); a pane keeps its session and whether
/// it was private. Who reads its thread is only ever narrowed from there
/// (Jake, 2026-11-05): nobody shared with or joining the team later
/// gains it. Only the [`CLOSED_KEPT`] panes and
/// [`CLOSED_SESSIONS_KEPT`] sessions that closed last are kept: control
/// lets only the machine's owner read the threads of older ones.
///
/// Kept in `closed.json`, apart from the layout, and written only when it
/// changes ([`StateDir::save_closed`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Closed {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub panes: BTreeMap<PaneId, ClosedPane>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sessions: BTreeMap<SessionId, ClosedSession>,
    /// Changed since it was last written.
    #[serde(skip)]
    pub dirty: bool,
}

/// Who read a closed pane or session: by principal id, from when (ms).
pub type ReadersAtClose = BTreeMap<String, u64>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosedPane {
    pub session: SessionId,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// When it closed (ms).
    #[serde(default)]
    pub at: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub readers: ReadersAtClose,
    /// It closed before the team's roster was known here: who of the
    /// team read it is added once it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pending: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosedSession {
    /// When it closed (ms).
    #[serde(default)]
    pub at: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub readers: ReadersAtClose,
    /// As [`ClosedPane::pending`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pending: bool,
}

/// How many closed panes, and closed sessions, [`Closed`] keeps.
pub const CLOSED_KEPT: usize = 2000;
pub const CLOSED_SESSIONS_KEPT: usize = 500;

impl Closed {
    pub fn is_empty(&self) -> bool {
        self.panes.is_empty() && self.sessions.is_empty()
    }

    /// A pane closed at `at` (ms), in `session`. Past [`CLOSED_KEPT`], the
    /// one that closed longest ago goes (of two at once, the lower id).
    pub fn pane(&mut self, pane: PaneId, session: SessionId, private: bool, at: u64, readers: (ReadersAtClose, bool)) {
        let (readers, pending) = readers;
        self.dirty = true;
        self.panes.insert(pane, ClosedPane { session, private, at, readers, pending });
        while self.panes.len() > CLOSED_KEPT {
            let Some(oldest) = self.panes.iter().min_by_key(|(id, c)| (c.at, **id)).map(|(id, _)| *id) else { break };
            self.panes.remove(&oldest);
        }
    }

    /// A session closed at `at` (ms): as [`Closed::pane`].
    pub fn session(&mut self, session: SessionId, at: u64, readers: (ReadersAtClose, bool)) {
        let (readers, pending) = readers;
        self.dirty = true;
        self.sessions.insert(session, ClosedSession { at, readers, pending });
        while self.sessions.len() > CLOSED_SESSIONS_KEPT {
            let Some(oldest) = self.sessions.iter().min_by_key(|(id, c)| (c.at, **id)).map(|(id, _)| *id) else {
                break;
            };
            self.sessions.remove(&oldest);
        }
    }
}

/// What a restore needs to know about a pane beyond its place in the layout.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PaneMeta {
    pub policy: Policy,
    pub cwd: Option<String>,
    pub command: Option<String>,
    /// Shell integration for this pane's shells (`None`: the default, on).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integration: Option<bool>,
    /// The machine it runs on; `None` is this host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<MachineId>,
    /// What the block is (a terminal unless it says otherwise).
    #[serde(default, rename = "type", skip_serializing_if = "is_terminal")]
    pub kind: BlockType,
    /// Keep the pane when its program ends (`arugula run`), across
    /// restarts too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hold: bool,
    /// A non-terminal block's config: what makes it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<serde_json::Value>,
    /// Never shown to anyone but the owner (M14).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// Started through MCP (M16): by which client, for which agent block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_by: Option<arugula_proto::StartedBy>,
    /// A person moved, resized, focused or docked it after an agent opened
    /// it (#1589): theirs now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub touched: bool,
    /// The guest (principal id) behind it: they started it, or an agent
    /// of theirs did. Such an agent asks the owner for nothing in their
    /// name (#234's invites).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<String>,
    /// The agent conversation running in it (#146), for a restart to
    /// resume.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<PaneConversation>,
    /// Someone picked its restart policy (a pane left at the default that
    /// runs Claude Code resumes its conversation).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub policy_set: bool,
    /// A terminal made as an editor block (#1734): the editor it runs
    /// (`nvim`). The mux only keeps it and shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
}

/// An agent's conversation in a pane (#146), as its hooks or Claude
/// Code's session files said.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneConversation {
    /// `claude`, `codex`.
    pub agent: String,
    /// Its session id: checked by [`crate::resume::valid_id`] before it's
    /// kept, and passed as an argument, never as shell text.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript: Option<String>,
    /// Where it runs: it's resumed there (the pane's shell may be
    /// elsewhere, after `cd dir && claude`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// The agent was running in the pane when last looked: a restart
    /// resumes only then.
    #[serde(default)]
    pub running: bool,
}

fn is_terminal(k: &BlockType) -> bool {
    *k == BlockType::Terminal
}

#[derive(Debug, Clone)]
pub struct StateDir {
    root: PathBuf,
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

pub fn private_dir(path: &Path) -> io::Result<()> {
    crate::perm::dir_mode(fs::DirBuilder::new().recursive(true), 0o700).create(path)
}

fn private_file() -> OpenOptions {
    let mut o = OpenOptions::new();
    crate::perm::open_mode(&mut o, 0o600);
    o
}

/// Write a file so that it is either entirely old or entirely new, even
/// across a crash or power loss.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    replace_atomic(path, bytes).map_err(io::Error::from)
}

/// How [`replace_atomic`] failed: whether the file changed.
#[derive(Debug)]
pub enum ReplaceError {
    /// Before the replacement: the file holds what it did.
    NotReplaced(io::Error),
    /// After it: the file holds the new bytes, though a crash could still
    /// bring the old ones back.
    NotSynced(io::Error),
}

impl From<ReplaceError> for io::Error {
    fn from(e: ReplaceError) -> Self {
        match e {
            ReplaceError::NotReplaced(e) | ReplaceError::NotSynced(e) => e,
        }
    }
}

/// [`write_atomic`], for a caller that keeps a copy of what the file holds
/// and so needs to know whether it changed.
pub fn replace_atomic(path: &Path, bytes: &[u8]) -> Result<(), ReplaceError> {
    let tmp = path.with_extension("tmp");
    let written = (|| {
        let mut f = private_file().write(true).create(true).truncate(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    })();
    written.map_err(ReplaceError::NotReplaced)?;
    // The rename itself, on disk. (Windows can't open a directory as a
    // file; NTFS journals the rename.)
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        File::open(dir).and_then(|d| d.sync_all()).map_err(ReplaceError::NotSynced)?;
    }
    Ok(())
}

impl StateDir {
    pub fn open(root: PathBuf) -> io::Result<Self> {
        private_dir(&root)?;
        // Blocks of every type live in `blocks/` (`panes/` before M6).
        // Programs that outlived the old daemon still write their exit
        // records under `panes/`, so it stays as a link.
        let old = root.join("panes");
        if old.is_dir() && !old.is_symlink() && !root.join("blocks").exists() {
            fs::rename(&old, root.join("blocks"))?;
            // Only Unix daemons ever had `panes/`.
            #[cfg(unix)]
            std::os::unix::fs::symlink("blocks", &old)?;
        }
        private_dir(&root.join("blocks"))?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn pane_dir(&self, pane: PaneId) -> PathBuf {
        self.root.join("blocks").join(pane.to_string())
    }

    pub fn load_layout(&self) -> io::Result<Option<Saved>> {
        let bytes = match fs::read(self.root.join("layout.json")) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let saved: Saved = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
        if saved.version != LAYOUT_VERSION {
            return Err(io::Error::other(format!("layout.json version {} (want {LAYOUT_VERSION})", saved.version)));
        }
        Ok(Some(saved))
    }

    pub fn save_layout(&self, saved: &Saved) -> io::Result<()> {
        write_atomic(&self.root.join("layout.json"), &serde_json::to_vec_pretty(saved).map_err(io::Error::other)?)
    }

    /// The panes and sessions that closed ([`Closed`]): none if there's no
    /// file, or it can't be read (said, and kept aside).
    pub fn load_closed(&self) -> Closed {
        let path = self.root.join("closed.json");
        match fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                tracing::warn!(error = %e, "closed.json is unreadable; only the owner reads closed panes' threads");
                let _ = fs::rename(&path, self.root.join(format!("closed.json.unreadable-{}", now_ms())));
                Closed::default()
            }),
            Err(_) => Closed::default(),
        }
    }

    /// Write [`Closed`], compactly.
    pub fn save_closed(&self, closed: &Closed) -> io::Result<()> {
        write_atomic(&self.root.join("closed.json"), &serde_json::to_vec(closed).map_err(io::Error::other)?)
    }

    /// Pane directories with no pane in the layout (closed while the daemon
    /// was down, or left by a crash) are retired like closed panes.
    pub fn remove_strays(&self, keep: &[PaneId]) {
        let Ok(entries) = fs::read_dir(self.root.join("blocks")) else {
            return;
        };
        for e in entries.flatten() {
            let id = e.file_name().to_str().and_then(|n| n.parse::<PaneId>().ok());
            if let Some(id) = id.filter(|id| !keep.contains(id)) {
                retire_dir(&e.path(), id);
            }
        }
    }

    /// Delete closed panes' history older than `max_age_ms`.
    pub fn prune_closed(&self, max_age_ms: u64) {
        let Ok(entries) = fs::read_dir(self.root.join("closed")) else { return };
        let cutoff = now_ms().saturating_sub(max_age_ms);
        for e in entries.flatten() {
            let closed_at = e.file_name().to_str().and_then(|n| n.rsplit_once('-')?.1.parse::<u64>().ok());
            if closed_at.is_some_and(|t| t < cutoff) {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    }

    /// Keep a pane's or machine's lifecycle event (#1035). Appended whole
    /// or not at all as far as a reader cares: a torn last line is skipped.
    pub fn record_system(&self, e: &SystemEvent) -> io::Result<()> {
        let path = self.root.join("events.jsonl");
        if fs::metadata(&path).is_ok_and(|m| m.len() >= SYSTEM_EVENTS_BYTES) {
            fs::rename(&path, self.root.join("events.1.jsonl"))?;
        }
        let mut line = serde_json::to_vec(e).map_err(io::Error::other)?;
        line.push(b'\n');
        private_file().create(true).append(true).open(&path)?.write_all(&line)
    }

    /// The lifecycle events kept since `since_ms`, oldest first. A line
    /// that doesn't parse (torn, or a kind from a newer daemon) is skipped.
    pub fn system_events(&self, since_ms: u64) -> Vec<SystemEvent> {
        ["events.1.jsonl", "events.jsonl"]
            .iter()
            .filter_map(|n| fs::read_to_string(self.root.join(n)).ok())
            .flat_map(|text| {
                text.lines().filter_map(|l| serde_json::from_str::<SystemEvent>(l).ok()).collect::<Vec<_>>()
            })
            .filter(|e| e.event.at_ms >= since_ms)
            .collect()
    }

    /// Every pane directory with history: open panes, then closed ones.
    pub fn pane_dirs(&self) -> Vec<(PaneId, bool, PathBuf)> {
        let mut out = Vec::new();
        for (sub, open) in [("blocks", true), ("closed", false)] {
            let Ok(entries) = fs::read_dir(self.root.join(sub)) else { continue };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let id = name.split('-').next().and_then(|n| n.parse::<PaneId>().ok());
                if let Some(id) = id {
                    out.push((id, open, e.path()));
                }
            }
        }
        out.sort_by_key(|(id, open, _)| (!*open, *id));
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "e", rename_all = "snake_case")]
pub enum Event {
    Resize {
        cols: u16,
        rows: u16,
    },
    Restore {
        at_ms: u64,
    },
    /// Wall time at this offset (written at most once a second of output),
    /// for timing exports.
    Time {
        at_ms: u64,
    },
    /// A prompt was drawn.
    Prompt {
        at_ms: u64,
    },
    /// A command started; its output follows.
    Command {
        at_ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        /// Who typed it (M13).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
        /// What it is; none is a command (older records, shells).
        #[serde(default, skip_serializing_if = "HistoryKind::is_command")]
        kind: HistoryKind,
    },
    /// Someone else started typing here (M13): one record per handoff, not
    /// per keystroke.
    Driver {
        at_ms: u64,
        who: String,
    },
    /// The command that started last finished.
    End {
        at_ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exit: Option<i32>,
    },
    Cwd {
        path: String,
    },
    Notify {
        at_ms: u64,
        title: String,
        body: String,
    },
    Bell {
        at_ms: u64,
    },
}

/// A lifecycle event as `events.jsonl` keeps it (#1035): the event the
/// follow stream sent (same time, so the same id), and where it happened,
/// for a session's read after its pane has closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemEvent {
    #[serde(flatten)]
    pub event: arugula_proto::Event,
    /// The session its pane was in; a machine's, every session with a
    /// pane on it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sessions: Vec<SessionId>,
    /// Its pane was private (M14): only the owner reads it once closed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
}

impl SystemEvent {
    /// Whether `/api/events` replays this kind from the store.
    pub fn kept(kind: &arugula_proto::EventKind) -> bool {
        use arugula_proto::EventKind as K;
        matches!(kind, K::Exit { .. } | K::Opened | K::Closed | K::Machine { .. })
    }
}

/// One index line: `{"o":offset,"e":kind,...}`.
#[derive(Serialize, Deserialize)]
struct Line {
    o: u64,
    #[serde(flatten)]
    event: Event,
}

/// One pane's output on disk: append-only segments, an index of events by
/// offset, and the latest checkpoint.
pub struct PaneLog {
    dir: PathBuf,
    /// Start offsets of the segments, oldest first.
    segments: Vec<u64>,
    current: Option<File>,
    end: u64,
    retain: u64,
}

impl PaneLog {
    pub fn open(dir: PathBuf) -> io::Result<Self> {
        Self::open_with(dir, RETAIN_BYTES)
    }

    pub fn open_with(dir: PathBuf, retain: u64) -> io::Result<Self> {
        private_dir(&dir)?;
        let mut segments: Vec<u64> = fs::read_dir(&dir)?
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.strip_prefix("seg-")?.strip_suffix(".log")?.parse().ok())
            .collect();
        segments.sort_unstable();
        let end = match segments.last() {
            Some(start) => start + fs::metadata(dir.join(seg_name(*start)))?.len(),
            None => 0,
        };
        Ok(Self { dir, segments, current: None, end, retain })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Stream offset just past the last byte written.
    pub fn end(&self) -> u64 {
        self.end
    }

    /// Oldest offset still on disk.
    pub fn start(&self) -> u64 {
        self.segments.first().copied().unwrap_or(self.end)
    }

    pub fn append(&mut self, data: &[u8]) -> io::Result<()> {
        let mut data = data;
        while !data.is_empty() {
            let seg_start = match self.segments.last() {
                Some(s) if self.end - s < SEGMENT_BYTES => *s,
                _ => {
                    self.segments.push(self.end);
                    self.current = None;
                    self.end
                }
            };
            if self.current.is_none() {
                let path = self.dir.join(seg_name(seg_start));
                self.current = Some(private_file().create(true).append(true).open(&path)?);
            }
            let room = (SEGMENT_BYTES - (self.end - seg_start)) as usize;
            let (now, rest) = data.split_at(room.min(data.len()));
            self.current.as_mut().unwrap().write_all(now)?;
            self.end += now.len() as u64;
            data = rest;
        }
        self.enforce_retention();
        Ok(())
    }

    fn enforce_retention(&mut self) {
        while self.segments.len() > 1 && self.end - self.segments[0] > self.retain {
            let _ = fs::remove_file(self.dir.join(seg_name(self.segments[0])));
            self.segments.remove(0);
        }
    }

    pub fn sync(&mut self) -> io::Result<()> {
        if let Some(f) = &self.current {
            f.sync_data()?;
        }
        Ok(())
    }

    /// The bytes from `from` (clamped to what is still on disk) to the end.
    pub fn read_from(&self, from: u64) -> io::Result<(u64, Vec<u8>)> {
        let from = from.clamp(self.start(), self.end);
        let mut out = Vec::with_capacity((self.end - from) as usize);
        for (i, start) in self.segments.iter().enumerate() {
            let next = self.segments.get(i + 1).copied().unwrap_or(self.end);
            if next <= from {
                continue;
            }
            let mut f = File::open(self.dir.join(seg_name(*start)))?;
            f.seek(SeekFrom::Start(from.saturating_sub(*start)))?;
            f.read_to_end(&mut out)?;
        }
        Ok((from, out))
    }

    /// At most `max` bytes from `from` (clamped to what is on disk).
    pub fn read_range(&self, from: u64, max: usize) -> io::Result<(u64, Vec<u8>)> {
        let from = from.clamp(self.start(), self.end);
        let want = ((self.end - from) as usize).min(max);
        let mut out = Vec::with_capacity(want);
        for (i, start) in self.segments.iter().enumerate() {
            let next = self.segments.get(i + 1).copied().unwrap_or(self.end);
            if next <= from || out.len() >= want {
                continue;
            }
            let mut f = File::open(self.dir.join(seg_name(*start)))?;
            f.seek(SeekFrom::Start(from.max(*start) - start))?;
            let room = (want - out.len()) as u64;
            f.take(room).read_to_end(&mut out)?;
        }
        Ok((from, out))
    }

    pub fn record(&mut self, offset: u64, event: Event) -> io::Result<()> {
        let mut line = serde_json::to_vec(&Line { o: offset, event }).map_err(io::Error::other)?;
        line.push(b'\n');
        let path = self.dir.join("index");
        private_file().create(true).append(true).open(&path)?.write_all(&line)
    }

    pub fn events(&self) -> Vec<(u64, Event)> {
        read_events(&self.dir)
    }

    pub fn save_checkpoint(&mut self, offset: u64, bytes: &[u8]) -> io::Result<()> {
        self.sync()?;
        let mut out = format!("offset {offset}\n").into_bytes();
        out.extend_from_slice(bytes);
        write_atomic(&self.dir.join("checkpoint"), &out)
    }

    pub fn load_checkpoint(&self) -> Option<(u64, Vec<u8>)> {
        let bytes = fs::read(self.dir.join("checkpoint")).ok()?;
        let nl = bytes.iter().position(|b| *b == b'\n')?;
        let offset = std::str::from_utf8(&bytes[..nl]).ok()?.strip_prefix("offset ")?.parse().ok()?;
        Some((offset, bytes[nl + 1..].to_vec()))
    }

    /// Forget all history; the stream carries on from the same offset.
    pub fn purge(&mut self) -> io::Result<()> {
        self.current = None;
        for s in self.segments.drain(..) {
            let _ = fs::remove_file(self.dir.join(seg_name(s)));
        }
        let _ = fs::remove_file(self.dir.join("index"));
        let _ = fs::remove_file(self.dir.join("checkpoint"));
        Ok(())
    }

    /// The pane closed: keep its history a while (for `arugula history`
    /// and `search`) under `closed/<id>-<time>`.
    pub fn retire(self, pane: PaneId) {
        // Closed first: Windows won't move a directory with open files.
        let dir = self.dir.clone();
        drop(self);
        retire_dir(&dir, pane);
    }
}

/// A pane directory's index. Reads M2's space-separated lines too.
pub fn read_events(dir: &Path) -> Vec<(u64, Event)> {
    let Ok(text) = fs::read_to_string(dir.join("index")) else {
        return vec![];
    };
    parse_events(&text)
}

/// An index's lines (a synced copy's, say), as events.
pub fn parse_events(text: &str) -> Vec<(u64, Event)> {
    text.lines()
        .filter_map(|l| {
            if l.starts_with('{') {
                let line: Line = serde_json::from_str(l).ok()?;
                return Some((line.o, line.event));
            }
            let mut w = l.split_whitespace();
            let offset = w.next()?.parse().ok()?;
            let event = match w.next()? {
                "resize" => Event::Resize { cols: w.next()?.parse().ok()?, rows: w.next()?.parse().ok()? },
                "restore" => Event::Restore { at_ms: w.next()?.parse().ok()? },
                _ => return None,
            };
            Some((offset, event))
        })
        .collect()
}

/// Days a closed pane's history is kept.
pub const CLOSED_RETENTION_MS: u64 = 7 * 24 * 3600 * 1000;

fn retire_dir(dir: &Path, pane: PaneId) {
    let Some(root) = dir.parent().and_then(Path::parent) else { return };
    let closed = root.join("closed");
    if private_dir(&closed).is_err() || fs::rename(dir, closed.join(format!("{pane}-{}", now_ms()))).is_err() {
        let _ = fs::remove_dir_all(dir);
    }
}

fn seg_name(start: u64) -> String {
    format!("seg-{start:020}.log")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("arugula-store-{name}-{}-{}", std::process::id(), now_ms()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    /// A `layout.json` a release saved loads, its panes' conversations
    /// with it, and saves back as it was: a renamed type drops no field.
    #[test]
    fn release_layout_loads() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../proto/fixtures/stored/layout.json");
        let bytes = fs::read(&fixture).unwrap();
        let root = tmp("release-layout");
        let store = StateDir::open(root.clone()).unwrap();
        fs::write(root.join("layout.json"), &bytes).unwrap();
        let saved = store.load_layout().unwrap().unwrap();
        let conversations: Vec<&PaneConversation> = saved.panes.values().filter_map(|m| m.session.as_ref()).collect();
        assert_eq!(conversations.len(), 14);
        assert!(conversations.iter().all(|c| c.agent == "claude" && c.transcript.is_some() && c.cwd.is_some()));
        let was: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(serde_json::to_value(&saved).unwrap(), was);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn log_appends_rotates_reads_and_reopens() {
        let dir = tmp("log");
        let mut log = PaneLog::open(dir.clone()).unwrap();
        let chunk = vec![b'a'; 3 * 1024 * 1024];
        log.append(&chunk).unwrap();
        log.append(b"hello").unwrap();
        log.append(&chunk).unwrap();
        assert_eq!(log.end(), 6 * 1024 * 1024 + 5);
        assert_eq!(log.segments, vec![0, SEGMENT_BYTES]);
        let (from, bytes) = log.read_from(3 * 1024 * 1024).unwrap();
        assert_eq!(from, 3 * 1024 * 1024);
        assert_eq!(&bytes[..5], b"hello");
        assert_eq!(bytes.len() as u64, log.end() - from);
        // Bounded reads, across a segment boundary.
        let (from, part) = log.read_range(SEGMENT_BYTES - 2, 4).unwrap();
        assert_eq!((from, part.as_slice()), (SEGMENT_BYTES - 2, &b"aaaa"[..]));
        let (_, tail) = log.read_range(3 * 1024 * 1024, 1 << 30).unwrap();
        assert_eq!(tail, bytes);
        drop(log);
        let log = PaneLog::open(dir.clone()).unwrap();
        assert_eq!(log.end(), 6 * 1024 * 1024 + 5);
        // Modes are Unix's; Windows has the profile's ACL.
        #[cfg(unix)]
        assert_eq!(
            std::os::unix::fs::PermissionsExt::mode(&fs::metadata(dir.join(seg_name(0))).unwrap().permissions())
                & 0o777,
            0o600
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn retention_drops_oldest_segments() {
        let dir = tmp("retain");
        let mut log = PaneLog::open_with(dir.clone(), SEGMENT_BYTES * 2).unwrap();
        for _ in 0..5 {
            log.append(&vec![b'x'; SEGMENT_BYTES as usize]).unwrap();
        }
        assert_eq!(log.segments.len(), 2);
        assert_eq!(log.start(), 3 * SEGMENT_BYTES);
        assert_eq!(log.read_from(0).unwrap().0, 3 * SEGMENT_BYTES, "clamped to what is kept");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn index_and_checkpoint_round_trip() {
        let dir = tmp("index");
        let mut log = PaneLog::open(dir.clone()).unwrap();
        log.record(0, Event::Resize { cols: 80, rows: 24 }).unwrap();
        log.record(42, Event::Restore { at_ms: 7 }).unwrap();
        let cmd = Event::Command {
            at_ms: 9,
            text: Some("echo \"a;b\"".into()),
            cwd: None,
            by: None,
            kind: HistoryKind::Command,
        };
        log.record(50, cmd.clone()).unwrap();
        assert_eq!(
            log.events(),
            vec![(0, Event::Resize { cols: 80, rows: 24 }), (42, Event::Restore { at_ms: 7 }), (50, cmd)]
        );
        // M2's format still reads.
        fs::write(dir.join("index"), "0 resize 80 24\n60 restore 5\n").unwrap();
        assert_eq!(log.events(), vec![(0, Event::Resize { cols: 80, rows: 24 }), (60, Event::Restore { at_ms: 5 })]);
        log.save_checkpoint(42, b"state\nbytes").unwrap();
        assert_eq!(log.load_checkpoint(), Some((42, b"state\nbytes".to_vec())));
        log.append(b"abc").unwrap();
        log.purge().unwrap();
        assert_eq!(log.load_checkpoint(), None);
        assert!(log.events().is_empty());
        log.append(b"def").unwrap();
        assert_eq!(log.read_from(0).unwrap(), (3, b"def".to_vec()), "offsets carry on after a purge");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn system_events_round_trip_rotate_and_skip_bad_lines() {
        use arugula_proto::{Event as E, EventKind as K, MachineState};
        let root = tmp("system-events");
        let store = StateDir::open(root.clone()).unwrap();
        assert!(store.system_events(0).is_empty(), "no file yet is no events");
        let opened = SystemEvent {
            event: E { at_ms: 10, pane: Some(3), kind: K::Opened, id: String::new() },
            sessions: vec![1],
            private: false,
        };
        let gone = SystemEvent {
            event: E {
                at_ms: 20,
                pane: None,
                kind: K::Machine { machine: 2, state: MachineState::Gone },
                id: String::new(),
            },
            sessions: vec![],
            private: false,
        };
        store.record_system(&opened).unwrap();
        // A torn line and a kind this daemon doesn't know are skipped.
        fs::OpenOptions::new()
            .append(true)
            .open(root.join("events.jsonl"))
            .unwrap()
            .write_all(b"{\"at_ms\":15,\"type\":\"from_the_future\"}\n{\"at_ms\":1")
            .unwrap();
        fs::OpenOptions::new().append(true).open(root.join("events.jsonl")).unwrap().write_all(b"\n").unwrap();
        store.record_system(&gone).unwrap();
        assert_eq!(store.system_events(0), vec![opened.clone(), gone.clone()]);
        assert_eq!(store.system_events(11), vec![gone.clone()]);

        // Past the cap, the file moves aside and reads still see both.
        // Write access, not append: Windows won't resize an append-only
        // handle. Closed before the rotation renames the file.
        let f = fs::OpenOptions::new().write(true).open(root.join("events.jsonl")).unwrap();
        f.set_len(SYSTEM_EVENTS_BYTES).unwrap();
        drop(f);
        let closed = SystemEvent {
            event: E { at_ms: 30, pane: Some(3), kind: K::Closed, id: String::new() },
            sessions: vec![1],
            private: true,
        };
        store.record_system(&closed).unwrap();
        assert!(root.join("events.1.jsonl").exists());
        assert_eq!(store.system_events(0), vec![opened, gone, closed]);
        let _ = fs::remove_dir_all(&root);
    }

    /// Past what's kept, the pane or session that closed longest ago goes,
    /// whatever its id.
    #[test]
    fn closed_keeps_the_ones_that_closed_last() {
        let mut c = Closed::default();
        c.pane(5, 1, false, 10, Default::default());
        for i in 0..CLOSED_KEPT as u32 {
            c.pane(1000 + i, 1, false, 100 + u64::from(i), Default::default());
        }
        c.pane(1, 1, true, 1_000_000, (BTreeMap::from([("account:a2".into(), 7)]), false));
        assert_eq!(c.panes.len(), CLOSED_KEPT);
        assert!(!c.panes.contains_key(&5) && !c.panes.contains_key(&1000), "the two that closed first");
        let readers = BTreeMap::from([("account:a2".into(), 7)]);
        assert_eq!(c.panes[&1], ClosedPane { session: 1, private: true, at: 1_000_000, readers, pending: false });
        c.session(9, 1, Default::default());
        for s in 0..CLOSED_SESSIONS_KEPT as u32 {
            c.session(100 + s, 50, Default::default());
        }
        assert_eq!(c.sessions.len(), CLOSED_SESSIONS_KEPT);
        assert!(!c.sessions.contains_key(&9));

        // Its own file, compact, read back as it was.
        let dir = tmp("closed");
        let state = StateDir::open(dir.clone()).unwrap();
        assert!(state.load_closed().is_empty());
        state.save_closed(&c).unwrap();
        let back = state.load_closed();
        assert_eq!((back.panes, back.sessions), (c.panes, c.sessions));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn layout_saves_atomically_and_privately() {
        let dir = tmp("layout");
        let state = StateDir::open(dir.clone()).unwrap();
        assert_eq!(state.load_layout().unwrap(), None);
        let mut mux = Mux::new();
        mux.apply(arugula_core::Intent::NewSession { name: None, from_pane: None, project: None }).unwrap();
        let saved = Saved {
            version: LAYOUT_VERSION,
            saved_at_ms: 1,
            mux,
            panes: [(
                1,
                PaneMeta { policy: Policy::Rerun { confirm: true }, cwd: Some("/tmp".into()), ..Default::default() },
            )]
            .into(),
            machines: BTreeMap::new(),
            next_machine: 1,
        };
        state.save_layout(&saved).unwrap();
        assert_eq!(state.load_layout().unwrap(), Some(saved));
        // Modes are Unix's; Windows has the profile's ACL.
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&dir).unwrap().permissions()) & 0o777, 0o700);
        fs::remove_dir_all(dir).unwrap();
    }
}
