//! A voice call's transcriber on this machine (Arugula #1922, aru-146).
//!
//! When its owner joins a call nobody transcribes, control asks this
//! machine (`calls.transcribe`), if it listed the calls' ops: it does while
//! the `call-transcriber` flag is on and `uv` is here. The daemon then runs
//! `transcriber.py` under `uv run --script`, one per call, and speaks JSON
//! lines with it over stdio (the script's docs have the messages). It asks
//! control for the transcriber's token with this machine's credential and
//! hands the worker only that: nothing here holds LiveKit's secret, and the
//! worker no control credential.
//!
//! What the worker hears comes back as [`TranscriptItem`]s, which [`Batch`]
//! gathers into posts of about 30 seconds, ended at a pause in the talk, or
//! at once for a pause or resume. Control posts each as a `transcript`
//! message that pushes nobody and wakes no agent. The worker leaves 30
//! seconds after the last person does, or on `calls.stop`; its last batch
//! says so, which ends the call's lease.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use arugula_control_wire::{
    chat::{
        CallTranscriberAsk, CallTranscript, ChatCallTicket, TranscriptItem, agent_room_call_transcriber,
        agent_room_call_transcript,
    },
    forge::{CallStopAsk, CallTranscribeAsk, OpAnswer},
};
use serde::Deserialize;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::watch,
};

use crate::{control::CloudRefused, server::App};

/// The worker, written next to the state dir's other files when it runs.
const SCRIPT: &str = include_str!("calls/transcriber.py");

/// A batch is posted once its first item is this old, at the next pause in
/// the talk ([`QUIET`])...
const BATCH: Duration = Duration::from_secs(30);
/// ...or once it's this old, pause or not.
const BATCH_MOST: Duration = Duration::from_secs(45);
/// No line ended this long: a pause in the talk.
const QUIET: Duration = Duration::from_millis(1500);
/// A batch's Markdown stays well under control's 8 KiB a message.
const BATCH_BYTES: usize = 6 * 1024;
/// How long the worker has to leave once it's told to stop.
const STOP_GRACE: Duration = Duration::from_secs(20);

/// A call transcribed here: its lease, and its stop.
type Running = (String, watch::Sender<bool>);

/// The calls transcribed here, by room.
static RUNNING: LazyLock<Mutex<HashMap<String, Running>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// `uv`, if it's here: on the daemon's `PATH`, or where its installers put
/// it.
fn uv() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let p = dir.join("uv");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    [home.join(".local/bin/uv"), home.join(".cargo/bin/uv"), "/opt/homebrew/bin/uv".into(), "/usr/local/bin/uv".into()]
        .into_iter()
        .find(|p| p.is_file())
}

/// Whether this machine transcribes calls: its owner turned the flag on,
/// and it can run the worker.
pub fn can(state_dir: &Path) -> bool {
    crate::lab_flags::on(state_dir, arugula_proto::flags::CALL_TRANSCRIBER) && uv().is_some()
}

/// `calls.transcribe`: start a worker for the room's call.
pub async fn transcribe(app: &Arc<App>, ask: CallTranscribeAsk) -> OpAnswer {
    let state = app.control.state_dir().to_owned();
    if !can(&state) {
        return OpAnswer::Cant { why: "this machine doesn't transcribe calls".into() };
    }
    let Some(uv) = uv() else { return OpAnswer::Cant { why: "no uv here".into() } };
    let (stop, stopped) = watch::channel(false);
    {
        let mut running = RUNNING.lock().unwrap();
        if running.contains_key(&ask.room) {
            return OpAnswer::Cant { why: "it already transcribes that call".into() };
        }
        running.insert(ask.room.clone(), (ask.lease.clone(), stop));
    }
    let app = app.clone();
    crate::task::spawn(async move {
        let room = ask.room.clone();
        let lease = ask.lease.clone();
        if let Err(e) = run(&app, &uv, &state, ask, stopped).await {
            tracing::warn!("call transcriber for {room}: {e}");
        }
        let mut running = RUNNING.lock().unwrap();
        if running.get(&room).is_some_and(|(l, _)| *l == lease) {
            running.remove(&room);
        }
    });
    OpAnswer::Done { url: None, routed: None }
}

/// `calls.stop`: the worker posts what it has and leaves.
pub fn stop(ask: &CallStopAsk) -> OpAnswer {
    if let Some((lease, stop)) = RUNNING.lock().unwrap().get(&ask.room)
        && *lease == ask.lease
    {
        let _ = stop.send(true);
    }
    OpAnswer::Done { url: None, routed: None }
}

/// What the worker says, one JSON line each.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Said {
    Joined,
    Item { item: TranscriptItem },
    People {},
    Leaving { why: String },
    Error { error: String },
}

/// A batch of a call's transcript on its way to control.
#[derive(Debug, Default)]
pub struct Batch {
    items: Vec<TranscriptItem>,
    first: Option<Instant>,
    last_line: Option<Instant>,
    bytes: usize,
}

impl Batch {
    /// Add `item`, heard at `now`: whether to post now (a pause or a
    /// resume, or a full batch).
    pub fn push(&mut self, item: TranscriptItem, now: Instant) -> bool {
        self.first.get_or_insert(now);
        let now_post = match &item {
            TranscriptItem::Line(l) => {
                self.last_line = Some(now);
                self.bytes += l.name.len() + l.text.len() + 8;
                false
            }
            TranscriptItem::Paused(_) | TranscriptItem::Resumed(_) => true,
        };
        self.items.push(item);
        now_post || self.bytes >= BATCH_BYTES
    }

    /// Whether it's time to post at `now`: about 30 seconds of it, at a
    /// pause in the talk, or 45 seconds whatever.
    pub fn due(&self, now: Instant) -> bool {
        let Some(first) = self.first else { return false };
        let age = now.duration_since(first);
        let quiet = self.last_line.is_none_or(|l| now.duration_since(l) >= QUIET);
        age >= BATCH_MOST || (age >= BATCH && quiet)
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The items to post, leaving it empty.
    pub fn take(&mut self) -> Vec<TranscriptItem> {
        let items = std::mem::take(&mut self.items);
        *self = Batch::default();
        items
    }

    /// Put back what didn't post, before anything newer.
    fn put_back(&mut self, mut items: Vec<TranscriptItem>, now: Instant) {
        items.append(&mut self.items);
        self.bytes = items.iter().map(item_bytes).sum();
        self.items = items;
        self.first = Some(self.first.map_or(now, |f| f.min(now)));
    }
}

fn item_bytes(i: &TranscriptItem) -> usize {
    match i {
        TranscriptItem::Line(l) => l.name.len() + l.text.len() + 8,
        _ => 0,
    }
}

/// Control said this machine's lease is gone (409): stop.
fn gone(e: &CloudRefused) -> bool {
    matches!(e, CloudRefused::Said { status: 409 | 403 | 404, .. })
}

fn said(e: &CloudRefused) -> String {
    match e {
        CloudRefused::Said { said, .. } => said.clone(),
        other => format!("{other:?}"),
    }
}

/// Post `items` (and whether it's the last) under `lease`.
async fn post(app: &App, room: &str, lease: &str, items: Vec<TranscriptItem>, last: bool) -> Result<(), CloudRefused> {
    let batch = CallTranscript { lease: lease.to_owned(), items, last };
    let body = serde_json::to_value(&batch).unwrap_or_default();
    app.control.cloud(reqwest::Method::POST, &agent_room_call_transcript(room), Some(&body)).await.map(|_| ())
}

/// Write the worker where `uv` can run it, if it isn't there as it is.
fn script(state: &Path) -> std::io::Result<PathBuf> {
    let dir = state.join("calls");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("transcriber.py");
    if std::fs::read_to_string(&path).ok().as_deref() != Some(SCRIPT) {
        std::fs::write(&path, SCRIPT)?;
    }
    Ok(path)
}

/// One call's worker, start to end.
async fn run(
    app: &Arc<App>,
    uv: &Path,
    state: &Path,
    ask: CallTranscribeAsk,
    mut stopped: watch::Receiver<bool>,
) -> Result<(), String> {
    let room = ask.room.as_str();
    let token_ask = serde_json::to_value(CallTranscriberAsk { lease: ask.lease.clone() }).unwrap_or_default();
    let ticket = app
        .control
        .cloud(reqwest::Method::POST, &agent_room_call_transcriber(room), Some(&token_ask))
        .await
        .map_err(|e| format!("its token: {}", said(&e)))?;
    let ticket: ChatCallTicket = serde_json::from_value(ticket).map_err(|e| format!("its token: {e}"))?;
    let path = script(state).map_err(|e| format!("writing the worker: {e}"))?;
    let log = std::fs::File::create(state.join("calls").join("transcriber.log")).ok();
    let mut child = tokio::process::Command::new(uv)
        .args(["run", "--quiet", "--script"])
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(log.map_or_else(Stdio::null, Stdio::from))
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("starting the worker: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("the worker's stdin")?;
    let stdout = child.stdout.take().ok_or("the worker's stdout")?;
    let join = serde_json::json!({
        "type": "join",
        "url": ticket.url,
        "token": ticket.token,
        "hint": ask.hint,
        "paused": ask.paused,
        "stt": std::env::var("ARUGULA_TRANSCRIBER_STT").unwrap_or_else(|_| "auto".into()),
    });
    stdin.write_all(format!("{join}\n").as_bytes()).await.map_err(|e| format!("telling the worker to join: {e}"))?;

    let mut lines = BufReader::new(stdout).lines();
    let mut batch = Batch::default();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut stopping: Option<Instant> = None;
    let mut ended = false;
    loop {
        let mut post_now = false;
        tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(line)) => match serde_json::from_str::<Said>(&line) {
                    Ok(Said::Item { item }) => post_now = batch.push(item, Instant::now()),
                    Ok(Said::Leaving { why }) => {
                        tracing::info!("call transcriber for {room} leaves: {why}");
                        ended = true;
                    }
                    Ok(Said::Error { error }) => tracing::warn!("call transcriber for {room}: {error}"),
                    Ok(Said::Joined | Said::People {}) => {}
                    Err(_) => {}
                },
                // The worker is gone.
                Ok(None) | Err(_) => ended = true,
            },
            _ = stopped.changed(), if stopping.is_none() => {
                stopping = Some(Instant::now());
                let _ = stdin.write_all(b"{\"type\":\"stop\"}\n").await;
            }
            _ = tick.tick() => {
                post_now = batch.due(Instant::now());
                if stopping.is_some_and(|s| s.elapsed() > STOP_GRACE) {
                    ended = true;
                }
            }
        }
        if ended {
            break;
        }
        if post_now && !batch.is_empty() {
            let items = batch.take();
            if let Err(e) = post(app, room, &ask.lease, items.clone(), false).await {
                if gone(&e) {
                    tracing::info!("call transcriber for {room}: control says {}", said(&e));
                    let _ = stdin.write_all(b"{\"type\":\"stop\"}\n").await;
                    return Ok(());
                }
                // Control's away: try again with the next.
                tracing::warn!("call transcriber for {room}: posting: {}", said(&e));
                batch.put_back(items, Instant::now());
            }
        }
    }
    let items = batch.take();
    let _ = child.start_kill();
    post(app, room, &ask.lease, items, true).await.map_err(|e| format!("its last batch: {}", said(&e)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use arugula_control_wire::chat::{CallPause, CallSpeaker, TranscriptLine};

    fn line(text: &str) -> TranscriptItem {
        TranscriptItem::Line(TranscriptLine {
            speaker: CallSpeaker { kind: "account".into(), id: "a".into() },
            name: "Ada".into(),
            text: text.into(),
            at: 0,
            end: 0,
        })
    }

    /// A batch posts at the first pause in the talk after 30 seconds, or at
    /// 45 whatever; a pause or resume posts at once.
    #[test]
    fn a_batch_waits_for_a_pause_after_thirty_seconds() {
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let mut b = Batch::default();
        assert!(!b.due(t0 + s(100)), "nothing to post");
        assert!(!b.push(line("one"), t0));
        assert!(!b.due(t0 + s(29)));
        assert!(!b.push(line("two"), t0 + s(30)));
        assert!(!b.due(t0 + s(31)), "still talking");
        assert!(b.due(t0 + s(32)), "a pause after 30 s");
        assert!(!b.push(line("three"), t0 + s(44)));
        assert!(b.due(t0 + s(45)), "45 s, pause or not");
        assert_eq!(b.take().len(), 3);
        assert!(b.is_empty() && !b.due(t0 + s(200)));

        let by = CallSpeaker { kind: "account".into(), id: "b".into() };
        assert!(b.push(TranscriptItem::Paused(CallPause { by, name: "Bo".into(), at: 1 }), t0));
    }

    /// A batch that fills up posts before its time, and one that didn't
    /// post goes first next time.
    #[test]
    fn a_full_batch_posts_and_a_failed_one_goes_first() {
        let t0 = Instant::now();
        let mut b = Batch::default();
        let long = "x".repeat(1000);
        let full = (0..10).any(|_| b.push(line(&long), t0));
        assert!(full, "past {BATCH_BYTES} bytes");
        let failed = b.take();
        b.push(line("newer"), t0);
        b.put_back(failed, t0);
        let items = b.take();
        assert_eq!(items.len(), 8);
        assert!(matches!(&items[7], TranscriptItem::Line(l) if l.text == "newer"));
    }

    /// The worker's messages read as the script writes them.
    #[test]
    fn the_workers_lines_read() {
        let item: Said = serde_json::from_str(
            r#"{"type": "item", "item": {"kind": "line", "speaker": {"kind": "account", "id": "a"}, "name": "Ada", "text": "Hi.", "at": 1, "end": 2}}"#,
        )
        .unwrap();
        assert!(matches!(item, Said::Item { item: TranscriptItem::Line(_) }));
        let people: Said = serde_json::from_str(r#"{"type": "people", "people": []}"#).unwrap();
        assert!(matches!(people, Said::People {}));
        let leaving: Said = serde_json::from_str(r#"{"type": "leaving", "why": "empty"}"#).unwrap();
        assert!(matches!(leaving, Said::Leaving { why } if why == "empty"));
    }

    /// The script says the topics the page uses.
    #[test]
    fn the_worker_uses_the_pages_topics() {
        assert!(SCRIPT.contains(r#"CONTROL_TOPIC = "transcript.control""#));
        assert!(SCRIPT.contains(r#"LINES_TOPIC = "lk.transcription""#));
    }
}
