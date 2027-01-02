//! A voice call's transcriber on this machine (Arugula #1922, aru-146).
//!
//! When its owner joins a call nobody transcribes, control asks this
//! machine (`calls.transcribe`), if it listed the calls' ops: it does while
//! the `call-transcriber` flag is on and `uv` is here. The daemon then runs
//! `transcriber.py` under `uv run --script`, one per call, with a `uv`
//! cache of its own built and warmed as the daemon starts ([`warm`]), and
//! speaks JSON lines with it over stdio (the script's docs have the messages). It asks
//! control for the transcriber's token with this machine's credential and
//! hands the worker only that: nothing here holds LiveKit's secret, and the
//! worker no control credential.
//!
//! What the worker hears comes back as [`TranscriptItem`]s, which [`Batch`]
//! gathers into posts of about 30 seconds, each line once ([`Heard`]), ended at a pause in the talk, or
//! at once for a pause or resume. Control posts each as a `transcript`
//! message that pushes nobody and wakes no agent. The worker leaves 30
//! seconds after the last person does, or on `calls.stop`; its last batch
//! says so, which ends the call's lease.
//!
//! A character on the call (Arugula #2002) is a mode of the same worker
//! (`talker.py`): `calls.talk` moves the call's lease to the machine
//! running the character's session. Here, the daemon gets the character's
//! token and builds its talker's pack, both as the talker with the call's
//! read-only credential ([`Talkers`], registered by
//! `arugulad-control-tools`). The worker gets the token first
//! (`talker.start`) and joins, while the pack is read; the pack follows
//! (`talker.pack`, Arugula #2284), and the talker answers nothing without
//! it. It makes the talker's reads (`talker.read`) the same
//! way, and its hand-offs to the character's session (`talker.act`,
//! Arugula #2006): a request heard on the call, posted in the call's room
//! as the talker. It then watches that post's thread for the session's
//! reply, and sends it down (`talker.say`) to be spoken, while that talker
//! is on. If this machine already transcribes the call, the running worker
//! takes the new lease and starts talking; `calls.quiet` stops the talker
//! and leaves the transcript running. When its owner changes the
//! character's voice, `calls.voice` (Arugula #2057) sends it down
//! (`talker.voice`), and its next line is in the new voice. While it's on,
//! the call's guided session is watched and sent down when it changes, and
//! the talker's step words and notes move it (`talker.guided`, Arugula
//! #2242). Asked to hang
//! up (Arugula #2230), on the call or by its session ([`leave`], MCP's
//! `leave_call`: `talker.leave`), the talker says its goodbye and leaves,
//! ending the call for its owner when they're alone with it; it says
//! `quiet` {left}, and control is told to take it off, as for one that
//! couldn't join.
//!
//! A card the character's session raises for someone on the call, and its
//! answer, reach the talker too (`talker.card`, [`cards`], Arugula #2331),
//! which says it.
//!
//! While a character asked on waits for the call's worker, the daemon
//! tells control why (Arugula #2303): the warm-up is still going, or none
//! finished and the worker builds its own environment, or it's only
//! starting. The call bar names the machine and says so.
//!
//! When it left because everyone had (`ended`), control answers that batch
//! with the whole call's transcript, and this machine writes the call's
//! summary ([`summary`], Arugula #1923).

use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, LazyLock, Mutex, OnceLock},
    time::{Duration, Instant},
};

use arugula_control_wire::{
    chat::{
        CallCharacterJoining, CallCharacterOff, CallTranscriberAsk, CallTranscript, ChatCallTicket, ChatPosted,
        JoinStage, TranscriptItem, agent_room_call, agent_room_call_character, agent_room_call_character_joining,
        agent_room_call_transcriber, agent_room_call_transcript,
    },
    forge::{CallStopAsk, CallTalkAsk, CallTranscribeAsk, CallVoiceAsk, OpAnswer},
};
use arugula_proto::BlockType;
use futures_util::future::BoxFuture;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::{mpsc, watch},
};

use crate::{
    acting::{Acting, as_character},
    characters::{Character, Characters, on_calls, runs_session},
    control::CloudRefused,
    mux::Api,
    server::App,
};

pub mod cards;
mod later;
mod summary;

pub use later::{by_hand as summarise_by_hand, catch_up as catch_up_summaries, first as summaries_first};

/// The worker, written next to the state dir's other files when it runs.
const SCRIPT: &str = include_str!("calls/transcriber.py");
/// Its talker mode (Arugula #2002), which it imports from beside it.
const TALKER: &str = include_str!("calls/talker.py");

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

/// What the daemon tells a call's running worker.
#[derive(Debug)]
enum Down {
    /// Post what it has and leave (`calls.stop`).
    Stop,
    /// The call's lease is now this one, here (`calls.talk` on a machine
    /// that already transcribes the call).
    Lease(String),
    /// Bring this character, found running here, on (`calls.talk`): it
    /// joins when it's ready, however long that takes.
    Talk(Box<TalkAsk>),
    /// Take it off (`calls.quiet`).
    Quiet,
    /// Its voice changed (`calls.voice`, Arugula #2057).
    Voice(CallVoiceAsk),
    /// Its character's session asks its talker to hang up (`leave_call`,
    /// Arugula #2230): the session's name (none: the owner's own call),
    /// whether to end the call for its owner, and the answer.
    Leave(Box<LeaveAsk>),
    /// A card its character's session raised, or its answer (Arugula
    /// #2331).
    Card(Arc<cards::News>),
}

/// A [`Down::Talk`]: the ask and its character, when it was asked, and
/// whether the quick check confirmed its zone ([`checked`]).
#[derive(Debug)]
struct TalkAsk {
    ask: CallTalkAsk,
    c: Character,
    asked: Instant,
    zoned: bool,
}

/// A [`Down::Leave`]: the asking session (none: the owner's own call),
/// whether to end the call for its owner, and where the answer goes.
type LeaveAsk = (Option<String>, bool, tokio::sync::oneshot::Sender<Result<String, String>>);

/// How long `calls.talk` waits on its talker's quick check (the call's
/// room is in its zone) before it answers, under control's 5 seconds for
/// the answer (Arugula #2088). A check still going then is passed: the
/// pack checks the zone again, and a refusal there is posted in the call.
const TALK_CHECK: Duration = Duration::from_secs(3);

/// A call transcribed here: its lease, and the way to its worker.
type Running = (String, mpsc::UnboundedSender<Down>);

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

/// Whether this machine can put a character on a call too: it transcribes
/// calls, and this build has talkers ([`talkers`]).
pub fn can_talk(state_dir: &Path) -> bool {
    can(state_dir) && TALKERS.get().is_some()
}

/// What a talker needs from `arugulad-control-tools`, which registers it
/// ([`talkers`]): its pack (#2004) and its reads (#2005), each made as the
/// talker.
pub trait Talkers: Send + Sync + 'static {
    /// Begin `c`'s talker on `room`'s call, for its owner `owner`, with
    /// `people` on the call as the worker last saw them. Nothing is read
    /// yet: its pack is read once it's begun ([`TalkerSession::pack`]),
    /// while it joins (Arugula #2284).
    fn start<'a>(
        &'a self,
        app: &'a App,
        c: &'a Character,
        owner: &'a str,
        room: &'a str,
        people: Vec<Value>,
    ) -> BoxFuture<'a, Result<Arc<dyn TalkerSession>, String>>;
    /// What can refuse `c`'s talker on `room`'s call at once, before
    /// `calls.talk` answers: its room is in `c`'s zone (Arugula #2088).
    fn check<'a>(
        &'a self,
        app: &'a App,
        c: &'a Character,
        owner: &'a str,
        room: &'a str,
    ) -> BoxFuture<'a, Result<(), String>>;
    /// Say in `room`'s call, as `c`'s talker, that it couldn't join after
    /// `calls.talk` answered, and `why` (Arugula #2088).
    fn failed<'a>(
        &'a self,
        app: &'a App,
        c: &'a Character,
        owner: &'a str,
        room: &'a str,
        why: &'a str,
    ) -> BoxFuture<'a, Result<(), String>>;
    /// Post `text` in `room`'s call thread as `c`'s talker, as it is: that
    /// it can't speak here (Arugula #2102).
    fn post<'a>(
        &'a self,
        app: &'a App,
        c: &'a Character,
        owner: &'a str,
        room: &'a str,
        text: &'a str,
    ) -> BoxFuture<'a, Result<(), String>>;
}

/// One character's talker on one call, as [`Talkers::start`] began it.
pub trait TalkerSession: Send + Sync + 'static {
    /// Whom its calls to control are made as: the talker, with the call's
    /// read-only credential.
    fn acting(&self) -> Acting;
    /// Read its pack, for `talker.pack`: `prefix`, `tokens`, `tools`,
    /// `vocab`. Read as the talker, so what its zone refuses is refused
    /// here as before (Arugula #2284).
    fn pack<'a>(&'a self, app: &'a App) -> BoxFuture<'a, Result<Value, String>>;
    /// Answer a `talker.read` (`{id, tool, args}`) with its
    /// `talker.read.done`.
    fn read<'a>(&'a self, app: &'a App, ask: Value) -> BoxFuture<'a, Value>;
    /// Hand a `talker.act` (`{id, request, reading, who, name, said}`) to
    /// the character's session, and answer its `talker.act.done`: what the
    /// talker says now.
    fn act<'a>(&'a self, app: &'a App, ask: Value) -> BoxFuture<'a, Value>;
    /// The character's session's next reply in the thread of the hand-off
    /// at `thread`, after `after`, as words to say and its seq, once it
    /// comes; None if it doesn't in time.
    fn reply<'a>(&'a self, app: &'a App, thread: i64, after: i64) -> BoxFuture<'a, Option<(String, i64)>>;
    /// Post `text` in the thread at `thread`, as the talker: what the call
    /// never heard of it (Arugula #2271).
    fn note<'a>(&'a self, app: &'a App, thread: i64, text: &'a str) -> BoxFuture<'a, Result<(), String>>;
    /// Make a `talker.guided` move (`{id, guided, move}`, Arugula #2242) on
    /// the call's guided session, and answer its `talker.guided.done`.
    fn guided<'a>(&'a self, app: &'a App, ask: Value) -> BoxFuture<'a, Value>;
    /// The call's guided session for the talker (`talker.guided`
    /// {session}), when it changed since it was last told: read every
    /// [`GUIDED_EVERY`] while the talker is on.
    fn guided_now<'a>(&'a self, app: &'a App) -> BoxFuture<'a, Option<Value>>;
}

/// How often a talker's guided session is looked at (Arugula #2242): each
/// look reads control only as often as its own pace allows.
const GUIDED_EVERY: Duration = Duration::from_secs(3);

static TALKERS: OnceLock<Box<dyn Talkers>> = OnceLock::new();

/// Register what talkers need: `arugulad-control-tools` does, once.
pub fn talkers(t: Box<dyn Talkers>) {
    let _ = TALKERS.set(t);
}

/// `calls.transcribe`: start a worker for the room's call.
pub async fn transcribe(app: &Arc<App>, ask: CallTranscribeAsk) -> OpAnswer {
    let state = app.control.state_dir().to_owned();
    if !can(&state) {
        return OpAnswer::Cant { why: "this machine doesn't transcribe calls".into() };
    }
    let Some(uv) = uv() else { return OpAnswer::Cant { why: "no uv here".into() } };
    let (tx, rx) = mpsc::unbounded_channel();
    {
        let mut running = RUNNING.lock().unwrap();
        if running.contains_key(&ask.room) {
            return OpAnswer::Cant { why: "it already transcribes that call".into() };
        }
        running.insert(ask.room.clone(), (ask.lease.clone(), tx));
    }
    spawn(app, uv, state, ask, rx);
    OpAnswer::Done { url: None, routed: None }
}

/// Run `ask`'s worker, told what [`RUNNING`] says through `rx`.
fn spawn(app: &Arc<App>, uv: PathBuf, state: PathBuf, ask: CallTranscribeAsk, mut rx: mpsc::UnboundedReceiver<Down>) {
    let app = app.clone();
    crate::task::spawn(async move {
        let room = ask.room.clone();
        let ran = run(&app, &uv, &state, ask, &mut rx).await;
        // It left with no summary (it died, or was stopped, or the call
        // moved on): the call's summary comes once it's over (Arugula #2173).
        if ran != Ok(true) {
            later::catch_up(&app, later::AGAIN);
        }
        if let Err(e) = ran {
            tracing::warn!("call transcriber for {room}: {e}");
            // A talker asked for that it never got to: said in the call.
            while let Ok(d) = rx.try_recv() {
                if let Down::Talk(talk) = d {
                    let TalkAsk { ask, c, .. } = *talk;
                    let off = CallCharacterOff { lease: ask.lease, character: ask.character };
                    tell_failed(&app, &room, off, c, format!("its call worker didn't start: {e}"));
                }
            }
        }
        // Its entry is gone with it, whatever lease it ended under: no
        // other worker runs for the room here.
        RUNNING.lock().unwrap().remove(&room);
    });
}

/// Tell the worker of `room`'s call, if it runs here under `lease`.
fn tell(room: &str, lease: &str, down: Down) -> bool {
    match RUNNING.lock().unwrap().get(room) {
        Some((l, tx)) if l == lease => tx.send(down).is_ok(),
        _ => false,
    }
}

/// `calls.stop`: the worker posts what it has and leaves.
pub fn stop(ask: &CallStopAsk) -> OpAnswer {
    tell(&ask.room, &ask.lease, Down::Stop);
    OpAnswer::Done { url: None, routed: None }
}

/// `calls.talk` (Arugula #2002): bring the character on the call, with the
/// call's worker here: the running one, under the new lease, or a new one.
/// What can refuse it fast (its block, its zone) is the answer's `Cant`;
/// past that it's Done, and the talker joins once the worker is up, with
/// no limit on a cold start (Arugula #2088), its pack read meanwhile
/// (Arugula #2284). A failure then, its pack's too, is posted in the
/// call's thread ([`Talkers::failed`]).
pub async fn talk(app: &Arc<App>, ask: CallTalkAsk) -> OpAnswer {
    let asked = Instant::now();
    let state = app.control.state_dir().to_owned();
    if !can_talk(&state) {
        return OpAnswer::Cant { why: "this machine doesn't put characters on calls".into() };
    }
    let c = match here(app, &ask).await {
        Ok(c) => c,
        Err(why) => return OpAnswer::Cant { why },
    };
    let Some(owner) = app.control.account() else {
        return OpAnswer::Cant { why: "this machine isn't joined to control".into() };
    };
    let Some(talkers) = TALKERS.get() else { return OpAnswer::Cant { why: "this build has no talkers".into() } };
    let zoned = match checked(talkers.check(app, &c, &owner, &ask.room), TALK_CHECK).await {
        Ok(zoned) => zoned,
        Err(why) => {
            tracing::info!("call talker for {}: {why}", ask.room);
            return OpAnswer::Cant { why };
        }
    };
    let Some(uv) = uv() else { return OpAnswer::Cant { why: "no uv here".into() } };
    let (tx, rx) = mpsc::unbounded_channel();
    let fresh = {
        let mut running = RUNNING.lock().unwrap();
        match running.get_mut(&ask.room) {
            Some((lease, worker)) => {
                if worker.send(Down::Lease(ask.lease.clone())).is_err() {
                    return OpAnswer::Cant { why: "its transcriber here is leaving".into() };
                }
                *lease = ask.lease.clone();
                let _ = worker.send(Down::Talk(Box::new(TalkAsk { ask: ask.clone(), c, asked, zoned })));
                false
            }
            None => {
                let _ = tx.send(Down::Talk(Box::new(TalkAsk { ask: ask.clone(), c, asked, zoned })));
                running.insert(ask.room.clone(), (ask.lease.clone(), tx));
                true
            }
        }
    };
    if fresh {
        let transcribe = CallTranscribeAsk {
            room: ask.room.clone(),
            lease: ask.lease.clone(),
            hint: ask.hint.clone(),
            paused: ask.paused.clone(),
        };
        spawn(app, uv, state, transcribe, rx);
    }
    tell_joining(app, &ask);
    OpAnswer::Done { url: None, routed: None }
}

/// What a talker's quick `check` says within `wait`: whether it confirmed
/// the zone. One still going then is passed, never a refusal (Arugula
/// #2088), and checked again before the talker joins ([`zoned_token`]).
async fn checked(check: impl Future<Output = Result<(), String>>, wait: Duration) -> Result<bool, String> {
    match tokio::time::timeout(wait, check).await {
        Ok(done) => done.map(|()| true),
        Err(_) => Ok(false),
    }
}

/// The talker's token, once its zone is known to be the call's (Arugula
/// #2284): it joins before its pack is read, so a zone the quick check
/// didn't confirm (`zoned`) is checked alongside the token, and a refusal
/// is the talker's failure. It never joins a call its pack read would
/// refuse.
async fn zoned_token<T>(
    zoned: bool,
    check: impl Future<Output = Result<(), String>>,
    token: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    if zoned {
        return token.await;
    }
    let (check, token) = futures_util::join!(check, token);
    check?;
    token
}

/// Tell the person, in `room`'s call, that `c`'s talker couldn't join, and
/// `why`: never only a log line (Arugula #2088). Control is told first,
/// under the call's lease as it is now (`off`), so the call bar shows the
/// character off and offers Add again (Arugula #2090).
fn tell_failed(app: &Arc<App>, room: &str, off: CallCharacterOff, c: Character, why: String) {
    tracing::warn!("call talker for {room}: {why}");
    let (app, room) = (app.clone(), room.to_owned());
    crate::task::spawn(async move {
        let (method, path, body) = character_off(&room, &off);
        if let Err(e) = app.control.cloud(method, &path, Some(&body)).await {
            tracing::warn!("call talker for {room}: taking it off the call: {}", said(&e));
        }
        let (Some(talkers), Some(owner)) = (TALKERS.get(), app.control.account()) else { return };
        if let Err(e) = talkers.failed(&app, &c, &owner, &room, &why).await {
            tracing::warn!("call talker for {room}: saying it couldn't join: {e}");
        }
    });
}

/// Take `off`'s character off `room`'s call in control: it left by itself
/// (Arugula #2230), so the bar shows it off and offers Add again.
fn take_off(app: &Arc<App>, room: &str, off: CallCharacterOff) {
    tracing::info!("call talker for {room}: it hung up");
    let (app, room) = (app.clone(), room.to_owned());
    crate::task::spawn(async move {
        let (method, path, body) = character_off(&room, &off);
        if let Err(e) = app.control.cloud(method, &path, Some(&body)).await {
            tracing::warn!("call talker for {room}: taking it off the call: {}", said(&e));
        }
    });
}

/// Say once in `room`'s thread, as `c`'s talker, the line its join shows
/// the bar: it can't speak on this machine, and why (Arugula #2102).
fn tell_text_only(app: &Arc<App>, room: &str, c: Character, line: String) {
    tracing::info!("call talker for {room}: {line}");
    let (app, room) = (app.clone(), room.to_owned());
    crate::task::spawn(async move {
        let (Some(talkers), Some(owner)) = (TALKERS.get(), app.control.account()) else { return };
        if let Err(e) = talkers.post(&app, &c, &owner, &room, &line).await {
            tracing::warn!("call talker for {room}: saying it can't speak: {e}");
        }
    });
}

/// Tell control where this machine is in starting the call's worker for
/// `ask`'s character (Arugula #2303), under the call's lease: its stage
/// now ([`stage_of`]) and, while the warm-up is still going, again once
/// it's done. The call bar names the machine and says why a slow join is
/// slow. A worker already in the call makes it moot, and the bar says
/// nothing of it then.
fn tell_joining(app: &Arc<App>, ask: &CallTalkAsk) {
    let (app, room) = (app.clone(), ask.room.clone());
    let (lease, character) = (ask.lease.clone(), ask.character.clone());
    let mut warm = WARM.subscribe();
    crate::task::spawn(async move {
        loop {
            let now = *warm.borrow_and_update();
            let joining =
                CallCharacterJoining { lease: lease.clone(), character: character.clone(), stage: stage_of(now) };
            let (method, path, body) = character_joining(&room, &joining);
            if let Err(e) = app.control.cloud(method, &path, Some(&body)).await {
                // A control without the route (an older one) says nothing
                // of it: the bar says "getting its machine ready".
                return tracing::info!("call talker for {room}: saying how its join goes: {}", said(&e));
            }
            if now != Warm::Warming || warm.changed().await.is_err() {
                return;
            }
        }
    });
}

/// The call to control that says how `joining`'s character's join goes
/// on `room`'s call, as the lease's holder.
fn character_joining(room: &str, joining: &CallCharacterJoining) -> (reqwest::Method, String, Value) {
    (reqwest::Method::POST, agent_room_call_character_joining(room), serde_json::to_value(joining).unwrap_or_default())
}

/// The call to control that takes `off`'s character off `room`'s call,
/// with this machine's own credential, as the lease's holder.
fn character_off(room: &str, off: &CallCharacterOff) -> (reqwest::Method, String, Value) {
    (reqwest::Method::DELETE, agent_room_call_character(room), serde_json::to_value(off).unwrap_or_default())
}

/// Why a character can't join, after control's "… can't join the call: ".
const NOT_RUNNING: &str = "it isn't running on this machine now. Start it, then add it again";
const NOT_IT: &str = "the session running here under its name is another character's. Start it again \
                      from this project, then add it again";

/// `ask`'s character, running here as control said: the agent block of its
/// session (Arugula #2040).
async fn here(app: &App, ask: &CallTalkAsk) -> Result<Character, String> {
    let mut running = None;
    for p in app.mux.api(Api::Panes).await.unwrap_or_default() {
        let Some(b) = app.mux.api(|r| Api::Block(p.info.id, r)).await.flatten() else { continue };
        let config = b.config();
        let stopped = matches!(b.state()["status"].as_str(), Some("exited" | "stopped"));
        if b.kind() == BlockType::Agent && !stopped && runs_session(&config, &ask.session) {
            running = Some(config);
            break;
        }
    }
    is_character(&app.characters, running.as_ref(), ask)
}

/// Whether the block config `running` (none: no block runs the session) is
/// `ask`'s character: by the row this daemon learned, or the one its start
/// kept in the config (Arugula #1910), which a restart doesn't lose; a
/// board's lead by the one it is on calls only (Arugula #2140). A
/// chief of staff by its legacy name, started before characters, has no
/// row here: cloud backfilled one (#1903), and control named this session
/// for it, so it is that row, which its talker's pack and token go by,
/// and its session reads that row's talker's posts as its own (Arugula
/// #2236).
fn is_character(characters: &Characters, running: Option<&Value>, ask: &CallTalkAsk) -> Result<Character, String> {
    let c = on_calls(characters, running.ok_or(NOT_RUNNING)?).ok_or(NOT_IT)?;
    match &c.row {
        Some((id, zone)) if *id == ask.character && *zone == ask.zone => Ok(c),
        None => {
            characters.learn_talker(&c.session, &ask.character);
            Ok(Character { row: Some((ask.character.clone(), ask.zone.clone())), ..c })
        }
        Some(_) => Err(NOT_IT.into()),
    }
}

/// A call's talker asked by its session to hang up (`leave_call`, Arugula
/// #2230): `session` names the caller's character's session (none: the
/// owner's own call). It says its goodbye at the next gap and leaves, as
/// when asked on the call; with `end`, the call ends for its owner too,
/// only while they're alone with it. What to tell the session.
pub async fn leave(room: &str, session: Option<String>, end: bool) -> Result<String, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let sent = match RUNNING.lock().unwrap().get(room) {
        Some((_, worker)) => worker.send(Down::Leave(Box::new((session, end, tx)))).is_ok(),
        None => false,
    };
    if !sent {
        return Err(NO_TALKER.into());
    }
    rx.await.unwrap_or_else(|_| Err("its call worker here is leaving".into()))
}

/// No talker of a character's on the call here (`leave_call`).
const NO_TALKER: &str = "no character is on that call on this machine";

/// Whether the talker on a call may hang up as asked (Arugula #2230):
/// `on`, the character whose talker is on (none: none is); `session`,
/// the asking character's session (none: the owner's own call); `end`,
/// ending it for its owner, who must then be the only person on it
/// (`people`, as the worker last said, by their join's signed kind and
/// id). What to tell the session.
fn leaving(
    on: Option<&Character>,
    session: Option<&str>,
    end: bool,
    people: &[Value],
    owner: &str,
) -> Result<String, String> {
    let c = on.ok_or(NO_TALKER)?;
    if session.is_some_and(|s| s.trim() != c.session.trim()) {
        return Err(format!("the character on that call is {}'s talker, not yours", c.session));
    }
    if end && !alone(people, owner, c) {
        return Err(
            "others are on the call, so end would only take its owner off it: leave instead (end: false)".into()
        );
    }
    Ok(if end {
        "It says its goodbye at the next gap in the talk, then the call ends for its owner, and its summary follows."
    } else {
        "It says its goodbye at the next gap in the talk, then leaves the call; the call goes on."
    }
    .into())
}

/// Whether `owner` is the only person on the call with `c`'s talker: no
/// other account and no other character joined.
fn alone(people: &[Value], owner: &str, c: &Character) -> bool {
    let mine = c.row.as_ref().map(|(id, _)| id.as_str());
    let mut owned = false;
    for p in people {
        match (p["kind"].as_str(), p["id"].as_str()) {
            (Some("account"), Some(id)) if id == owner => owned = true,
            (Some("account"), _) => return false,
            (Some("character"), id) if id != mine => return false,
            _ => {}
        }
    }
    owned
}

/// `calls.quiet` (Arugula #2002): the character leaves the call; the
/// transcript goes on.
pub fn quiet(ask: &CallStopAsk) -> OpAnswer {
    tell(&ask.room, &ask.lease, Down::Quiet);
    OpAnswer::Done { url: None, routed: None }
}

/// What the worker says, one JSON line each.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Said {
    Joined,
    Item {
        item: TranscriptItem,
    },
    People {
        #[serde(default)]
        people: Vec<Value>,
    },
    Leaving {
        why: String,
    },
    Error {
        error: String,
    },
    /// Its talker is on the call (Arugula #2002); `text_only` says why it
    /// can't speak there, when it can't (Arugula #2102).
    Talking {
        #[serde(default)]
        text_only: Option<String>,
    },
    /// Its talker left it: `left`, by itself, asked to hang up (Arugula
    /// #2230).
    Quiet {
        #[serde(default)]
        left: bool,
    },
    /// Its talker couldn't join (Arugula #2088).
    #[serde(rename = "talker.failed")]
    TalkerFailed {
        error: String,
    },
    /// Its talker's voice failed on the call: it can't speak, and why
    /// (Arugula #2102).
    #[serde(rename = "talker.text_only")]
    TalkerTextOnly {
        text: String,
    },
    /// Its talker asks for one read (#2005).
    #[serde(rename = "talker.read")]
    TalkerRead {
        #[serde(flatten)]
        ask: Value,
    },
    /// Its talker hands a request to the character's session (#2006).
    #[serde(rename = "talker.act")]
    TalkerAct {
        #[serde(flatten)]
        ask: Value,
    },
    /// Its talker moves the call's guided session: a step word or a note
    /// (Arugula #2242).
    #[serde(rename = "talker.guided")]
    TalkerGuided {
        #[serde(flatten)]
        ask: Value,
    },
    /// Whether its talker said the session's reply at `seq` on the call,
    /// once it's done with it (Arugula #2271).
    #[serde(rename = "talker.said")]
    TalkerSpoke {
        seq: i64,
        said: bool,
    },
}

/// What's posted in a hand-off's thread the call never heard the answer
/// to (Arugula #2271): its reply there not said, or none yet when the
/// talker left.
const UNSAID: &str = "Not said on the call.";

/// The talker's hand-offs the call may never hear the answer to (Arugula
/// #2271), by thread. When the talker goes, each thread whose answer the
/// call didn't hear (a reply there left unsaid, or still being said, or
/// none yet) is told so ([`UNSAID`]), as the talker.
#[derive(Clone, Default)]
struct Unsaid(Arc<std::sync::Mutex<UnsaidIn>>);

#[derive(Default)]
struct UnsaidIn {
    /// By thread: whether a reply there was said.
    threads: std::collections::BTreeMap<i64, bool>,
    /// A reply sent down to be said, by its seq: its thread.
    saying: HashMap<i64, i64>,
    /// Every reply sent down, by its seq: each goes once (Arugula #2290).
    sent: std::collections::BTreeSet<i64>,
    /// The threads with a reply the talker didn't say.
    missed: std::collections::BTreeSet<i64>,
}

impl Unsaid {
    fn lock(&self) -> std::sync::MutexGuard<'_, UnsaidIn> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A hand-off went in, in `thread`: its answer is to come.
    fn handed(&self, thread: i64) {
        self.lock().threads.entry(thread).or_insert(false);
    }

    /// The reply at `seq`, in `thread`, goes down to be said: false when
    /// it went already: a reply is said once (Arugula #2290: Dec 14's "Good
    /// timing", read by two watches, said twice), whatever reads it again.
    fn relayed(&self, thread: i64, seq: i64) -> bool {
        let mut u = self.lock();
        if !u.sent.insert(seq) {
            return false;
        }
        u.threads.entry(thread).or_insert(false);
        u.saying.insert(seq, thread);
        true
    }

    /// The talker said, or didn't say, the reply at `seq`.
    fn said(&self, seq: i64, said: bool) {
        let mut u = self.lock();
        let Some(thread) = u.saying.remove(&seq) else { return };
        if said {
            u.threads.insert(thread, true);
        } else {
            u.missed.insert(thread);
        }
    }

    /// The threads whose answer the call didn't hear, in order, and none
    /// kept: the talker's gone.
    fn take(&self) -> Vec<i64> {
        let mut u = self.lock();
        let UnsaidIn { threads, saying, missed, .. } = std::mem::take(&mut *u);
        let saying: std::collections::BTreeSet<i64> = saying.into_values().collect();
        threads
            .into_iter()
            .filter(|(t, heard)| !heard || missed.contains(t) || saying.contains(t))
            .map(|(t, _)| t)
            .collect()
    }

    /// The talker's gone: tell each thread whose answer the call didn't
    /// hear, as `on`'s talker. With none on, they're only let go.
    fn tell(&self, app: &Arc<App>, room: &str, on: Option<&On>) {
        let threads = self.take();
        let Some(on) = on.filter(|_| !threads.is_empty()) else { return };
        tracing::info!(
            "call talker for {room}: {} answer(s) not said on the call: told in their threads",
            threads.len()
        );
        let (t, app, room) = (on.session.clone(), app.clone(), room.to_owned());
        crate::task::spawn(async move {
            for thread in threads {
                if let Err(e) = t.note(&app, thread, UNSAID).await {
                    tracing::warn!("call talker for {room}: thread {thread} not told its answer wasn't said: {e}");
                }
            }
        });
    }
}

/// How long a hand-off's answer is waited for: as long as each read of
/// its thread waits (`call_acts::REPLY_FOR`).
const REPLY_FOR: Duration = Duration::from_secs(10 * 60);

/// A talker's hand-offs waiting for the session's reply. Control puts
/// every post of a call in the call's one thread (`CALL_ITEM_VIA`, Arugula
/// #2219), and a thread is one level deep, so a hand-off can't have a
/// thread of its own, and a reply doesn't say which one it answers. One
/// watch reads the call's thread for them all, and each reply answers the
/// oldest still waiting (Arugula #2290: a watch for each, all reading the
/// one thread, said Dec 14's "Good timing" twice).
type Waiting = Arc<std::sync::Mutex<WaitingIn>>;

#[derive(Default)]
struct WaitingIn {
    /// The hand-offs, and what their speakers went on with (Arugula
    /// #2187, as the hand-off's seq again), still to be answered, oldest
    /// first.
    handoffs: VecDeque<i64>,
    /// When the last of them went in.
    last: Option<Instant>,
    /// The watch reading for them, once one is.
    watch: Option<u64>,
}

/// The watch: let go when it ends, or is aborted.
struct Watch(Waiting, u64);

impl Watch {
    fn lock(w: &Waiting) -> std::sync::MutexGuard<'_, WaitingIn> {
        w.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The hand-off at `handoff` went in: the watch, unless one is on
    /// already, which now reads on for it too.
    fn start(w: &Waiting, handoff: i64) -> Option<Self> {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let mut u = Self::lock(w);
        u.handoffs.push_back(handoff);
        u.last = Some(Instant::now());
        if u.watch.is_some() {
            return None;
        }
        let id = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        u.watch = Some(id);
        Some(Self(w.clone(), id))
    }

    /// A reply came: the hand-off it answers, and whether any is still to
    /// be answered. One reply may answer them all: then the watch reads on
    /// until its time is up, and says any more there is. Done, it's let
    /// go at once, so a hand-off after it starts a watch of its own.
    fn answered(w: &Waiting) -> (Option<i64>, bool) {
        let mut u = Self::lock(w);
        let handoff = u.handoffs.pop_front();
        if u.handoffs.is_empty() {
            u.watch = None;
            return (handoff, false);
        }
        (handoff, true)
    }

    /// Whether a hand-off went in within `most`: its answer may still come.
    fn fresh(w: &Waiting, most: Duration) -> bool {
        Self::lock(w).last.is_some_and(|t| t.elapsed() < most)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let mut u = Self::lock(&self.0);
        if u.watch == Some(self.1) {
            u.watch = None;
            u.handoffs.clear();
        }
    }
}

/// Who said which lines of a call, by when each started and ended: a line
/// is posted once (Arugula #2148). One person on two joins is heard on
/// both, a few ms apart: a line of theirs that shares more than half of
/// the shorter with one of theirs already posted is that line again. The
/// worker drops it first (`repeat`); this is the key it's posted by.
#[derive(Debug, Default)]
pub struct Heard {
    lines: HashMap<(String, String), Vec<(u64, u64)>>,
}

impl Heard {
    /// Whether `item` is to be posted: anything but a line heard already.
    pub fn first(&mut self, item: &TranscriptItem) -> bool {
        let TranscriptItem::Line(l) = item else { return true };
        let theirs = self.lines.entry((l.speaker.kind.clone(), l.speaker.id.clone())).or_default();
        let (at, end) = (l.at, l.end.max(l.at));
        let again = theirs.iter().any(|&(a, e)| {
            let shared = e.min(end).saturating_sub(a.max(at));
            shared > 0 && shared * 2 > (e - a).min(end - at)
        });
        if !again {
            theirs.push((at, end));
            if theirs.len() > 8 {
                theirs.remove(0);
            }
        }
        !again
    }
}

/// A batch of a call's transcript on its way to control.
#[derive(Debug, Default)]
pub struct Batch {
    items: Vec<TranscriptItem>,
    first: Option<Instant>,
    last_line: Option<Instant>,
    bytes: usize,
    /// Batches that didn't post, oldest first: each goes again as it was,
    /// so under the same key (Arugula #2152).
    unsent: VecDeque<Vec<TranscriptItem>>,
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
        self.items.is_empty() && self.unsent.is_empty()
    }

    /// The items to post, leaving it empty but for what didn't post.
    pub fn take(&mut self) -> Vec<TranscriptItem> {
        let items = std::mem::take(&mut self.items);
        let unsent = std::mem::take(&mut self.unsent);
        *self = Batch { unsent, ..Batch::default() };
        items
    }

    /// The next batch to post: the oldest that didn't post, as it was,
    /// else the one gathered.
    fn next(&mut self) -> Option<Vec<TranscriptItem>> {
        self.unsent.pop_front().or_else(|| Some(self.take()).filter(|i| !i.is_empty()))
    }

    /// Put back a batch that didn't post, to go first, unchanged, next
    /// time: merged with newer items, it would have another key.
    fn put_back(&mut self, items: Vec<TranscriptItem>, now: Instant) {
        self.unsent.push_front(items);
        self.first = Some(self.first.map_or(now, |f| f.min(now)));
    }

    /// Everything left, oldest first: the last post's.
    fn rest(mut self) -> Vec<TranscriptItem> {
        let mut items: Vec<_> = self.unsent.drain(..).flatten().collect();
        items.append(&mut self.items);
        items
    }
}

/// A batch's key (Arugula #2152): what's in it, hashed, so a batch posted
/// again after its answer was lost is named as it was. Every line has its
/// speaker and times in ms, so two batches are never the same.
fn batch_key(items: &[TranscriptItem]) -> Option<String> {
    let json = serde_json::to_vec(items).ok().filter(|_| !items.is_empty())?;
    Some(hex::encode(Sha256::digest(json)))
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

/// Post `items` under `lease`: whether it's the last, and whether the call
/// is over. Control's answer.
async fn post(
    app: &App,
    room: &str,
    lease: &str,
    items: Vec<TranscriptItem>,
    last: bool,
    ended: bool,
) -> Result<serde_json::Value, CloudRefused> {
    let key = batch_key(&items);
    let batch = CallTranscript { lease: lease.to_owned(), items, last, ended, key };
    let body = serde_json::to_value(&batch).unwrap_or_default();
    app.control.cloud(reqwest::Method::POST, &agent_room_call_transcript(room), Some(&body)).await
}

/// What comes back to the worker's loop.
enum Back {
    /// Talk `n` (of [`Down::Talk`]) begun, or why not.
    Begun(u64, Result<(On, Value), String>),
    /// Talk `n`'s pack, read while it joined (Arugula #2284), or why not.
    Packed(u64, Result<Value, String>),
    /// Tell the worker this: a read's, hand-off's or guided move's answer.
    Tell(Value),
}

type Backs = mpsc::UnboundedSender<Back>;

/// Begin talk `n` in the background, however long it takes (a cold
/// worker): what it comes to goes back to the loop ([`ready`]), and then
/// its pack ([`packed`]), in that order.
fn bring_on(n: u64, back: &Backs, begin: impl Future<Output = Ready> + Send + 'static) {
    let back = back.clone();
    crate::task::spawn(async move {
        match begin.await {
            Ok((on, start, pack)) => {
                let _ = back.send(Back::Begun(n, Ok((on, start))));
                let _ = back.send(Back::Packed(n, pack.await));
            }
            Err(why) => {
                let _ = back.send(Back::Begun(n, Err(why)));
            }
        }
    });
}

/// [`begin`], owning what it needs, for [`bring_on`].
async fn begin_owned(app: Arc<App>, n: u64, talk: TalkAsk, people: Vec<Value>) -> Ready {
    begin(&app, n, &talk, people).await
}

/// What the loop does with what came back.
#[derive(Debug)]
enum Came {
    /// Tell the worker this: a `talker.start`, or its `talker.pack`.
    Tell(Value),
    /// The latest talker couldn't begin, or got no pack: say why in the
    /// call.
    Failed(String),
    /// A talker asked before a later `calls.talk` or `calls.quiet`.
    Stale,
}

/// What talk `n`'s result `c` means, with `talk_n` the latest asked: the
/// latest one begun is `talker`, and its `talker.start` goes down.
fn ready(n: u64, talk_n: u64, c: Result<(On, Value), String>, talker: &mut Option<On>) -> Came {
    match c {
        _ if n != talk_n => Came::Stale,
        Ok((on, start)) => {
            *talker = Some(on);
            Came::Tell(start)
        }
        Err(why) => Came::Failed(why),
    }
}

/// What talk `n`'s pack `p` means, with `on` the talker that's on: its
/// `talker.pack` goes down to it, or it failed. A pack for a talker that
/// isn't on any more is dropped.
fn packed(n: u64, on: Option<&On>, p: Result<Value, String>) -> Came {
    match p {
        _ if on.is_none_or(|on| on.n != n) => Came::Stale,
        Ok(pack) => Came::Tell(talker_pack(n, &pack)),
        Err(why) => Came::Failed(why),
    }
}

/// Write the worker where `uv` can run it, with its talker beside it, if
/// they aren't there as they are.
fn script(state: &Path) -> std::io::Result<PathBuf> {
    let dir = state.join("calls");
    std::fs::create_dir_all(&dir)?;
    for (name, text) in [("talker.py", TALKER), ("transcriber.py", SCRIPT)] {
        let path = dir.join(name);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text) {
            std::fs::write(&path, text)?;
        }
    }
    Ok(dir.join("transcriber.py"))
}

/// The worker's own `uv` cache, in the daemon's state (Arugula #2281):
/// its packages (~3.5 GB with their wheels) built once, out of reach of
/// `uv cache prune` and of a clear of `~/.cache`, either of which cost
/// the next call a rebuild of about a minute.
fn uv_cache(state: &Path) -> PathBuf {
    state.join("calls").join("uv")
}

/// `uv run` for the worker at `path`, under its own cache. The worker goes
/// with the daemon, even a SIGKILLed one (Arugula #2374): its stdin is a
/// pipe only the daemon holds, and it exits when that closes. On Linux,
/// `uv` itself is killed as the daemon dies too, so a build it's in the
/// middle of stops then, not once it's done. (That signal follows the
/// thread that spawned it, one of the runtime's workers, which last as
/// long as the daemon: never call this from `spawn_blocking`.)
fn worker(uv: &Path, state: &Path, path: &Path) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(uv);
    cmd.args(["run", "--quiet", "--script"]).arg(path).env("UV_CACHE_DIR", uv_cache(state));
    #[cfg(target_os = "linux")]
    {
        let daemon = nix::unistd::Pid::this();
        // SAFETY: prctl and getppid are async-signal-safe.
        unsafe {
            cmd.pre_exec(move || {
                nix::sys::prctl::set_pdeathsig(nix::sys::signal::Signal::SIGKILL)?;
                // It died before the signal was asked for.
                if nix::unistd::getppid() != daemon {
                    return Err(std::io::ErrorKind::BrokenPipe.into());
                }
                Ok(())
            });
        }
    }
    cmd
}

/// Where the worker's warm-up ([`warm`]) is, for what a character's slow
/// join says (Arugula #2303).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Warm {
    /// It didn't run: this machine didn't transcribe calls as the daemon
    /// started.
    NotRun,
    Warming,
    Warmed,
    Failed,
}

/// The warm-up's [`Warm`], watched by the joins waiting on it.
static WARM: LazyLock<watch::Sender<Warm>> = LazyLock::new(|| watch::channel(Warm::NotRun).0);

/// What a character's join says of the call's worker, the warm-up being
/// `warm`: it waits on the warm-up, or, with none finished, builds its own
/// environment first, or it's warm and only starting.
fn stage_of(warm: Warm) -> JoinStage {
    match warm {
        Warm::Warming => JoinStage::Warming,
        Warm::Warmed => JoinStage::Starting,
        Warm::NotRun | Warm::Failed => JoinStage::Building,
    }
}

/// Build the worker's packages and fetch and load its models, once, as
/// the daemon starts (so after each update too), when this machine
/// transcribes calls (Arugula #2281): a call then never waits on a cold
/// build. Its log is `calls/warm.log`; the daemon's says in one line
/// whether it built the packages and which models it fetched. A character
/// asked on meanwhile says it's waiting on it ([`WARM`], Arugula #2303).
///
/// A daemon an e2e run started doesn't (Arugula #2374): each has a state
/// dir of its own, so each would fetch its packages again, 100–500 MB a
/// run. Open's and cloud's Playwright runs set `E2E_ENV_SCRUBBED`
/// (`web/e2e/scrub-env.ts`), and every daemon they start inherits it.
pub fn warm(app: &Arc<App>) {
    if std::env::var_os("E2E_ENV_SCRUBBED").is_some() {
        return tracing::info!("call worker: not warmed: an e2e run started this daemon");
    }
    let state = app.control.state_dir().to_owned();
    let Some(uv) = uv() else { return };
    WARM.send_replace(Warm::Warming);
    crate::task::spawn(async move {
        let t0 = Instant::now();
        let path = match script(&state) {
            Ok(path) => path,
            Err(e) => {
                WARM.send_replace(Warm::Failed);
                return tracing::warn!("call worker: not warmed: writing it: {e}");
            }
        };
        let envs = || -> Vec<std::ffi::OsString> {
            let dir = uv_cache(&state).join("environments-v2");
            std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.file_name()).collect()).unwrap_or_default()
        };
        let before = envs();
        let log_path = state.join("calls").join("warm.log");
        let log = std::fs::File::create(&log_path).ok();
        // Its stdin is held open while it runs: it exits when that closes
        // ([`worker`]).
        let done = match worker(&uv, &state, &path)
            .arg("warm")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(log.map_or_else(Stdio::null, Stdio::from))
            .kill_on_drop(true)
            .spawn()
        {
            Ok(mut child) => {
                let _stdin = child.stdin.take();
                child.wait().await
            }
            Err(e) => Err(e),
        };
        WARM.send_replace(if matches!(&done, Ok(s) if s.success()) { Warm::Warmed } else { Warm::Failed });
        match done {
            Ok(s) if s.success() => {
                let built = envs().iter().any(|e| !before.contains(e));
                let log = std::fs::read_to_string(&log_path).unwrap_or_default();
                tracing::info!(
                    "call worker warmed in {} ms: {}; {}",
                    t0.elapsed().as_millis(),
                    if built { "built its packages" } else { "its packages were built" },
                    warmed_models(&log)
                );
            }
            Ok(s) => tracing::warn!("call worker: not warmed: it exited with {s}; see calls/warm.log"),
            Err(e) => tracing::warn!("call worker: not warmed: {e}"),
        }
    });
}

/// What `transcriber.py warm` fetched, from its last `warm:` line in
/// `log` (before its time, which the daemon says itself).
fn warmed_models(log: &str) -> &str {
    log.lines()
        .rev()
        .find_map(|l| l.strip_prefix("transcriber: warm: "))
        .and_then(|l| l.rsplit_once("; ready in").map(|(m, _)| m))
        .unwrap_or("its models aren't said")
}

/// `calls.voice` (Arugula #2057): the character's talker on the call
/// here, if it's on, speaks its next line in the new voice.
pub fn voice(ask: &CallVoiceAsk) -> OpAnswer {
    tell(&ask.room, &ask.lease, Down::Voice(ask.clone()));
    OpAnswer::Done { url: None, routed: None }
}

/// The talker on the call: its session, and which character it is, with
/// its template, for a voice change (Arugula #2057).
struct On {
    /// Which talk it is ([`Down::Talk`]'s count): its pack is its own.
    n: u64,
    session: Arc<dyn TalkerSession>,
    character: String,
    template: &'static arugula_proto::characters::Template,
}

/// The worker's `talker.voice` for `ask`, if it's for the talker that's
/// `on`: the voice as `talker.start` gives it ([`talker_start`]).
fn talker_voice(on: Option<&On>, ask: &CallVoiceAsk) -> Option<Value> {
    let on = on.filter(|on| on.character == ask.character)?;
    Some(json!({ "type": "talker.voice", "voice": on.template.voice_of(ask.voice.as_deref()) }))
}

/// What a talker coming on the call brings back to the worker's loop.
type Ready = Result<(On, Value, PackRead), String>;

/// A talker's pack being read while it joins (Arugula #2284).
type PackRead = futures_util::future::BoxFuture<'static, Result<Value, String>>;

/// Begin `talk`'s talker as it, talk `n` of its call: the character's
/// token for the call, with its pack read alongside (Arugula #2284). The
/// worker gets `talker.start` as soon as the token is in and the zone is
/// checked ([`zoned_token`]), and joins; the pack follows as `talker.pack`,
/// its read checking the zone again.
async fn begin(app: &Arc<App>, n: u64, talk: &TalkAsk, people: Vec<Value>) -> Ready {
    let TalkAsk { ask, c, asked, zoned } = talk;
    let asked = *asked;
    let talkers = TALKERS.get().ok_or("this build has no talkers")?;
    let owner = app.control.account().ok_or("this machine isn't joined to control")?;
    let session = talkers.start(app, c, &owner, &ask.room, people).await?;
    let pack = {
        let (session, app, room, word) = (session.clone(), app.clone(), ask.room.clone(), c.template.word.clone());
        crate::task::spawn(async move {
            let t0 = Instant::now();
            let pack = session.pack(&app).await;
            // How long the pack takes, by template: a board's lead's is one
            // round trip, a chief of staff's three (Arugula #2141).
            match &pack {
                Ok(p) => tracing::info!(
                    "call talker for {room}: its pack ({word}, {} tokens) read in {} ms, {} ms after it was asked",
                    p["tokens"],
                    t0.elapsed().as_millis(),
                    asked.elapsed().as_millis()
                ),
                Err(why) => {
                    tracing::info!("call talker for {room}: its pack failed in {} ms: {why}", t0.elapsed().as_millis())
                }
            }
            pack
        })
    };
    let ticket = async {
        let ticket = as_character(
            Some(session.acting()),
            app.control.cloud(reqwest::Method::POST, &agent_room_call(&ask.room), None),
        )
        .await
        .map_err(|e| format!("its token: {}", said(&e)))?;
        serde_json::from_value::<ChatCallTicket>(ticket).map_err(|e| format!("its token: {e}"))
    };
    let ticket = match zoned_token(*zoned, talkers.check(app, c, &owner, &ask.room), ticket).await {
        Ok(ticket) => ticket,
        Err(why) => {
            pack.abort();
            return Err(why);
        }
    };
    let machine = app.control.enrolled().map(|e| e.saved.cert.name.clone()).unwrap_or_default();
    let start = talker_start(n, &ticket, c.template, c.names(), ask, &owner, &machine);
    tracing::info!("call talker for {}: joining, {} ms after it was asked", ask.room, asked.elapsed().as_millis());
    let pack: PackRead = Box::pin(async move { pack.await.unwrap_or_else(|e| Err(format!("its pack: {e}"))) });
    Ok((On { n, session, character: ask.character.clone(), template: c.template }, start, pack))
}

/// The worker's `talker.start`, for talk `n`: the character's token (never
/// a control credential), its names, its voice, and which LLM and speaker,
/// with Claude Code's `claude` as the daemon finds it: under launchd the
/// worker's `PATH` has no `~/.local/bin` (Arugula #2054). `machine` is
/// this machine's name in control, for "can't speak on geek" (Arugula
/// #2102). Its pack comes after (`pack_later`, [`talker_pack`]).
fn talker_start(
    n: u64,
    ticket: &ChatCallTicket,
    template: &arugula_proto::characters::Template,
    names: [&str; 2],
    ask: &CallTalkAsk,
    owner: &str,
    machine: &str,
) -> Value {
    let env = |k: &str| std::env::var(k).unwrap_or_else(|_| "auto".into());
    json!({
        "type": "talker.start",
        "talk": n,
        "url": ticket.url,
        "token": ticket.token,
        "name": ticket.name,
        "names": names,
        "character": ask.character,
        "owner": owner,
        "machine": machine,
        "voice": template.voice_of(ask.voice.as_deref()),
        "pack_later": true,
        "llm": env("ARUGULA_TALKER_LLM"),
        "speaker": env("ARUGULA_TALKER_SPEAKER"),
        "claude": summary::claude().to_string_lossy(),
    })
}

/// The worker's `talker.pack` for talk `n` (Arugula #2284): what it
/// answers from, read while it joined.
fn talker_pack(n: u64, pack: &Value) -> Value {
    json!({
        "type": "talker.pack",
        "talk": n,
        "prefix": pack["prefix"],
        "tokens": pack["tokens"],
        "tools": pack["tools"],
        "vocab": pack["vocab"],
    })
}

/// The worker's log for `room`'s call, beside it: one per room, so two
/// calls at once don't write over each other's (Arugula #2054).
fn log_name(room: &str) -> String {
    let room: String = room.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    format!("transcriber-{room}.log")
}

/// One call's worker, start to end: whether the call's summary was asked
/// for (it ended, and control gave a ticket).
async fn run(
    app: &Arc<App>,
    uv: &Path,
    state: &Path,
    ask: CallTranscribeAsk,
    down: &mut mpsc::UnboundedReceiver<Down>,
) -> Result<bool, String> {
    let room = ask.room.as_str();
    let mut lease = ask.lease.clone();
    let token_ask = serde_json::to_value(CallTranscriberAsk { lease: ask.lease.clone() }).unwrap_or_default();
    let ticket = app
        .control
        .cloud(reqwest::Method::POST, &agent_room_call_transcriber(room), Some(&token_ask))
        .await
        .map_err(|e| format!("its token: {}", said(&e)))?;
    let ticket: ChatCallTicket = serde_json::from_value(ticket).map_err(|e| format!("its token: {e}"))?;
    let path = script(state).map_err(|e| format!("writing the worker: {e}"))?;
    let log = std::fs::File::create(state.join("calls").join(log_name(room))).ok();
    let mut child = worker(uv, state, &path)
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
    let mut heard = Heard::default();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut stopping: Option<Instant> = None;
    let mut ended = false;
    // The talker (Arugula #2002): who's on the call as the worker last
    // said, its session once it's on, and what comes back to this loop
    // from the tasks that begin it and answer its reads.
    let mut people: Vec<Value> = Vec::new();
    let mut talker: Option<On> = None;
    let mut talk_n = 0u64;
    // The character last asked on, and control's key for it, to say so
    // in the call if it can't join (Arugula #2088, #2090).
    let mut asked: Option<(Character, String)> = None;
    // The character whose talker is on, once it is: to say as it that it
    // can't speak, should its voice fail later (Arugula #2102).
    let mut speaking_as: Option<Character> = None;
    // When the talker last asked on was asked for, to log how long its
    // join took (Arugula #2284).
    let mut asked_at: Option<Instant> = None;
    let (back, mut came) = mpsc::unbounded_channel();
    // Its hand-offs being watched for a reply, in the call's thread: let go
    // when the talker leaves, so a reply is never said by the next one.
    let mut watching: Vec<tokio::task::AbortHandle> = Vec::new();
    let waiting = Waiting::default();
    // Its hand-offs' answers the call may never hear (Arugula #2271).
    let unsaid = Unsaid::default();
    // It left because everyone had: the call is over.
    let mut over = false;
    // The talker's look at the call's guided session, and when it began
    // (Arugula #2242).
    let mut guided_look: Option<(Instant, tokio::task::AbortHandle)> = None;
    loop {
        let mut post_now = false;
        let mut tell_worker: Option<Value> = None;
        tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(line)) => match serde_json::from_str::<Said>(&line) {
                    Ok(Said::Item { item }) if heard.first(&item) => post_now = batch.push(item, Instant::now()),
                    Ok(Said::Item { .. }) => tracing::info!("call transcriber for {room}: a line heard twice, posted once"),
                    Ok(Said::Leaving { why }) => {
                        tracing::info!("call transcriber for {room} leaves: {why}");
                        over = why == "empty";
                        ended = true;
                    }
                    Ok(Said::Error { error }) => tracing::warn!("call transcriber for {room}: {error}"),
                    // The talker's join failed in the worker: it isn't on.
                    Ok(Said::TalkerFailed { error }) => {
                        talker = None;
                        speaking_as = None;
                        watching.drain(..).for_each(|w| w.abort());
                        unsaid.tell(app, room, None);
                        if let Some((c, key)) = asked.take() {
                            let off = CallCharacterOff { lease: lease.clone(), character: key };
                            tell_failed(app, room, off, c, error);
                        }
                    }
                    Ok(Said::People { people: p }) => people = p,
                    Ok(Said::TalkerRead { ask }) => match &talker {
                        Some(t) => {
                            let (t, app, back) = (t.session.clone(), app.clone(), back.clone());
                            crate::task::spawn(async move {
                                let (t0, tool) = (Instant::now(), ask["tool"].as_str().unwrap_or("").to_owned());
                                let done = t.read(&app, ask).await;
                                // What a read gave, or why not, and how long it
                                // took (Arugula #2154: a failed one left no trace),
                                // never what it read: a Doc's headings are cut off.
                                // A Doc's says whether it came whole (#2237).
                                tracing::info!(
                                    "call talker read {tool}: {} in {} ms",
                                    match (done["error"].as_str(), done["shape"].as_str()) {
                                        (Some(why), _) => {
                                            format!("failed ({})", why.split(": its sections are").next().unwrap_or(why))
                                        }
                                        (None, Some(shape)) => format!("{shape}, {} tokens", done["tokens"]),
                                        (None, None) => format!("{} tokens", done["tokens"]),
                                    },
                                    t0.elapsed().as_millis()
                                );
                                let _ = back.send(Back::Tell(done));
                            });
                        }
                        None => {
                            tell_worker = Some(json!({ "type": "talker.read.done", "id": ask["id"], "ok": false,
                                "error": "no talker is on" }));
                        }
                    },
                    Ok(Said::TalkerAct { ask }) => match &talker {
                        Some(t) => {
                            let (t, app, back, waiting, unsaid) =
                                (t.session.clone(), app.clone(), back.clone(), waiting.clone(), unsaid.clone());
                            let more_of = ask["more_of"].as_i64();
                            watching.retain(|w| !w.is_finished());
                            let task = crate::task::spawn(async move {
                                let done = t.act(&app, ask).await;
                                let seq = done["seq"].as_i64().filter(|_| done["ok"] == json!(true));
                                let _ = back.send(Back::Tell(done));
                                let Some(seq) = seq else { return };
                                // What was added to a hand-off is answered
                                // with it (#2187); every hand-off is in the
                                // call's thread, read by one watch (#2290).
                                let handoff = more_of.unwrap_or(seq);
                                unsaid.handed(handoff);
                                let Some(_watch) = Watch::start(&waiting, handoff) else { return };
                                let mut after = seq;
                                loop {
                                    let Some((text, at)) = t.reply(&app, handoff, after).await else {
                                        // A hand-off went in since: read on for it.
                                        if Watch::fresh(&waiting, REPLY_FOR) {
                                            continue;
                                        }
                                        break;
                                    };
                                    after = at;
                                    let (to, more) = Watch::answered(&waiting);
                                    // The talker says whether it said it (`talker.said`),
                                    // weighed against the hand-off it answers (`for`,
                                    // Arugula #2358), never a guess from its words.
                                    let to = to.unwrap_or(handoff);
                                    if unsaid.relayed(to, at) {
                                        let say = json!({ "type": "talker.say", "text": text, "seq": at, "for": to });
                                        let _ = back.send(Back::Tell(say));
                                    }
                                    if !more {
                                        break;
                                    }
                                }
                            });
                            watching.push(task.abort_handle());
                        }
                        None => {
                            tell_worker = Some(json!({ "type": "talker.act.done", "id": ask["id"], "ok": false,
                                "say": "", "error": "no talker is on" }));
                        }
                    },
                    Ok(Said::TalkerGuided { ask }) => match &talker {
                        Some(t) => {
                            let (t, app, back) = (t.session.clone(), app.clone(), back.clone());
                            crate::task::spawn(async move {
                                let done = t.guided(&app, ask).await;
                                if let Some(why) = done["error"].as_str() {
                                    tracing::info!("call talker's guided session move failed: {why}");
                                }
                                let _ = back.send(Back::Tell(done));
                            });
                        }
                        None => {
                            tell_worker = Some(json!({ "type": "talker.guided.done", "id": ask["id"], "ok": false,
                                "error": "no talker is on" }));
                        }
                    },
                    // It's on: nothing left to say if it fails.
                    Ok(Said::Talking { text_only }) => {
                        if let Some(at) = asked_at.take() {
                            // Ask to join, warm (Arugula #2284).
                            tracing::info!("call talker for {room}: on the call {} ms after it was asked", at.elapsed().as_millis());
                        }
                        speaking_as = asked.take().map(|(c, _)| c);
                        if let (Some(line), Some(c)) = (text_only, &speaking_as) {
                            tell_text_only(app, room, c.clone(), line);
                        }
                        // The cards already waiting on people on the call,
                        // as control still has them (Arugula #2331).
                        if let Some(c) = &speaking_as {
                            let owner = app.control.account().unwrap_or_default();
                            let (app, back, session, people) =
                                (app.clone(), back.clone(), c.session.clone(), people.clone());
                            crate::task::spawn(async move {
                                if let Some(msg) = cards::seed(&app, &session, &people, &owner).await {
                                    let _ = back.send(Back::Tell(msg));
                                }
                            });
                        }
                    }
                    Ok(Said::TalkerTextOnly { text }) => {
                        if let Some(c) = &speaking_as {
                            tell_text_only(app, room, c.clone(), text);
                        }
                    }
                    Ok(Said::TalkerSpoke { seq, said }) => unsaid.said(seq, said),
                    Ok(Said::Quiet { left }) => {
                        // Asked to hang up, it left by itself: control is
                        // told, so the bar shows it off (Arugula #2230).
                        if let Some(key) = speaking_as.take().and_then(|c| c.row).map(|(id, _)| id).filter(|_| left) {
                            talk_n += 1;
                            unsaid.tell(app, room, talker.as_ref());
                            talker = None;
                            watching.drain(..).for_each(|w| w.abort());
                            take_off(app, room, CallCharacterOff { lease: lease.clone(), character: key });
                        }
                    }
                    Ok(Said::Joined) => {}
                    Err(_) => {}
                },
                // The worker is gone.
                Ok(None) | Err(_) => ended = true,
            },
            d = down.recv(), if stopping.is_none() => match d {
                Some(Down::Lease(l)) => {
                    tracing::info!("call transcriber for {room}: its lease moved here");
                    lease = l;
                }
                Some(Down::Talk(talk)) => {
                    talk_n += 1;
                    asked = Some((talk.c.clone(), talk.ask.character.clone()));
                    asked_at = Some(talk.asked);
                    speaking_as = None;
                    bring_on(talk_n, &back, begin_owned(app.clone(), talk_n, *talk, people.clone()));
                }
                Some(Down::Quiet) => {
                    // A talker still beginning is dropped when it's ready.
                    talk_n += 1;
                    unsaid.tell(app, room, talker.as_ref());
                    talker = None;
                    asked = None;
                    speaking_as = None;
                    watching.drain(..).for_each(|w| w.abort());
                    tell_worker = Some(json!({ "type": "talker.stop" }));
                }
                Some(Down::Leave(ask)) => {
                    let (session, end, done) = *ask;
                    let owner = app.control.account().unwrap_or_default();
                    let on = speaking_as.as_ref().filter(|_| talker.is_some());
                    let answer = leaving(on, session.as_deref(), end, &people, &owner);
                    if answer.is_ok() {
                        tell_worker = Some(json!({ "type": "talker.leave", "end": end }));
                    }
                    let _ = done.send(answer);
                }
                Some(Down::Card(news)) => {
                    let owner = app.control.account().unwrap_or_default();
                    let on = speaking_as.as_ref().filter(|_| talker.is_some());
                    tell_worker = on.and_then(|c| cards::told(&news, &c.session, &people, &owner));
                }
                Some(Down::Voice(ask)) => {
                    // Another character's, or none on: its next join reads
                    // the voice anyway.
                    tell_worker = talker_voice(talker.as_ref(), &ask);
                }
                Some(Down::Stop) | None => {
                    stopping = Some(Instant::now());
                    tell_worker = Some(json!({ "type": "stop" }));
                }
            },
            Some(b) = came.recv() => match b {
                Back::Tell(msg) => tell_worker = Some(msg),
                Back::Begun(n, c) => match ready(n, talk_n, c, &mut talker) {
                    Came::Tell(msg) => {
                        watching.drain(..).for_each(|w| w.abort());
                        // Another talker's: the last one's are only let go.
                        unsaid.tell(app, room, None);
                        tell_worker = Some(msg);
                    }
                    Came::Failed(why) => {
                        asked_at = None;
                        if let Some((c, key)) = asked.take() {
                            let off = CallCharacterOff { lease: lease.clone(), character: key };
                            tell_failed(app, room, off, c, why);
                        }
                    }
                    Came::Stale => {}
                },
                Back::Packed(n, p) => match packed(n, talker.as_ref(), p) {
                    Came::Tell(msg) => tell_worker = Some(msg),
                    // On the call with no pack, it never answers: it
                    // leaves, and says why, as a failed join does (Arugula
                    // #2284, #2088).
                    Came::Failed(why) => {
                        let key = talker.take().map(|t| t.character);
                        let c = speaking_as.take().or_else(|| asked.take().map(|(c, _)| c));
                        asked = None;
                        asked_at = None;
                        watching.drain(..).for_each(|w| w.abort());
                        unsaid.tell(app, room, None);
                        if let (Some(c), Some(key)) = (c, key) {
                            let off = CallCharacterOff { lease: lease.clone(), character: key };
                            tell_failed(app, room, off, c, why);
                        }
                        tell_worker = Some(json!({ "type": "talker.stop" }));
                    }
                    Came::Stale => {}
                },
            },
            _ = tick.tick() => {
                post_now = batch.due(Instant::now());
                let due = guided_look.as_ref().is_none_or(|(at, h)| h.is_finished() && at.elapsed() >= GUIDED_EVERY);
                if let (Some(t), true) = (&talker, due) {
                    let (t, app, back) = (t.session.clone(), app.clone(), back.clone());
                    let look = crate::task::spawn(async move {
                        if let Some(told) = t.guided_now(&app).await {
                            let _ = back.send(Back::Tell(told));
                        }
                    });
                    guided_look = Some((Instant::now(), look.abort_handle()));
                }
                if stopping.is_some_and(|s| s.elapsed() > STOP_GRACE) {
                    ended = true;
                }
            }
        }
        if let Some(msg) = tell_worker {
            let _ = stdin.write_all(format!("{msg}\n").as_bytes()).await;
        }
        if ended {
            break;
        }
        if post_now {
            while let Some(items) = batch.next() {
                let Err(e) = post(app, room, &lease, items.clone(), false, false).await else { continue };
                if gone(&e) {
                    tracing::info!("call transcriber for {room}: control says {}", said(&e));
                    let _ = stdin.write_all(b"{\"type\":\"stop\"}\n").await;
                    return Ok(false);
                }
                // Control's away, or its answer was lost: try again with
                // the next, under the same key.
                tracing::warn!("call transcriber for {room}: posting: {}", said(&e));
                batch.put_back(items, Instant::now());
                break;
            }
        }
    }
    watching.drain(..).for_each(|w| w.abort());
    // The call's over, or its worker gone: what its talker never said.
    unsaid.tell(app, room, talker.as_ref());
    if let Some((_, look)) = guided_look {
        look.abort();
    }
    // A talker asked for and never on, with people still on the call.
    if let Some((c, key)) = asked.take().filter(|_| stopping.is_none() && !over) {
        let off = CallCharacterOff { lease: lease.clone(), character: key };
        tell_failed(app, room, off, c, "its call worker stopped before it could join".into());
    }
    // What didn't post goes first, each under its own key; past one that
    // still doesn't, the rest goes in the last.
    while let Some(items) = batch.unsent.pop_front() {
        if let Err(e) = post(app, room, &lease, items.clone(), false, false).await {
            tracing::warn!("call transcriber for {room}: posting: {}", said(&e));
            batch.unsent.push_front(items);
            break;
        }
    }
    let items = batch.rest();
    let _ = child.start_kill();
    let posted =
        post(app, room, &lease, items, true, over).await.map_err(|e| format!("its last batch: {}", said(&e)))?;
    if let Some(ticket) = serde_json::from_value::<ChatPosted>(posted).ok().and_then(|p| p.call_summary) {
        summary::summarise(app, room, ticket).await;
        return Ok(true);
    }
    Ok(false)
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

    /// A character's join says what its worker waits on (Arugula #2303),
    /// to control under the call's lease.
    #[test]
    fn a_join_says_what_its_worker_waits_on() {
        assert_eq!(stage_of(Warm::Warming), JoinStage::Warming);
        assert_eq!(stage_of(Warm::Warmed), JoinStage::Starting);
        assert_eq!(stage_of(Warm::Failed), JoinStage::Building);
        assert_eq!(stage_of(Warm::NotRun), JoinStage::Building);
        let joining =
            CallCharacterJoining { lease: "cl_1".into(), character: "chr_1".into(), stage: JoinStage::Warming };
        let (method, path, body) = character_joining("ch_1", &joining);
        assert_eq!(method, reqwest::Method::POST);
        assert_eq!(path, "/api/daemon/chat/rooms/ch_1/call/character/joining");
        assert_eq!(body, json!({ "lease": "cl_1", "character": "chr_1", "stage": "warming" }));
    }

    /// The warm-up's one line (Arugula #2281): what it fetched, from the
    /// last `warm:` line of its log, without its time.
    #[test]
    fn the_warm_up_says_what_it_fetched() {
        let log = "Fetching 4 files: 100%\ntranscriber: warm: whisper in 1.9 s\ntalker: kokoro loaded in 0.3 s\n\
            transcriber: warm: fetched livekit/turn-detector, prince-canuma/Kokoro-82M; ready in 6.1 s\n";
        assert_eq!(warmed_models(log), "fetched livekit/turn-detector, prince-canuma/Kokoro-82M");
        let log = "transcriber: warm: every model was cached; ready in 6.0 s\n";
        assert_eq!(warmed_models(log), "every model was cached");
        assert_eq!(warmed_models("Traceback (most recent call last):\n"), "its models aren't said");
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
    /// post goes first next time, as it was: under the same key, apart from
    /// the newer (Arugula #2152).
    #[test]
    fn a_full_batch_posts_and_a_failed_one_goes_first() {
        let t0 = Instant::now();
        let mut b = Batch::default();
        let long = "x".repeat(1000);
        let full = (0..10).any(|_| b.push(line(&long), t0));
        assert!(full, "past {BATCH_BYTES} bytes");
        let failed = b.next().unwrap();
        let key = batch_key(&failed);
        b.push(line("newer"), t0);
        b.put_back(failed, t0);
        assert!(!b.is_empty() && b.due(t0 + Duration::from_secs(45)));
        let again = b.next().unwrap();
        assert_eq!((again.len(), batch_key(&again)), (7, key.clone()), "the same batch, the same key");
        let newer = b.next().unwrap();
        assert!(matches!(&newer[..], [TranscriptItem::Line(l)] if l.text == "newer"));
        assert_ne!(batch_key(&newer), key, "another batch, another key");
        assert!(b.next().is_none() && b.is_empty());

        // The last post takes what's left, oldest first.
        b.put_back(again, t0);
        b.push(line("last"), t0);
        let rest = b.rest();
        assert_eq!(rest.len(), 8);
        assert!(matches!(&rest[7], TranscriptItem::Line(l) if l.text == "last"));
        assert_eq!(batch_key(&[]), None, "an empty batch has none");
    }

    /// Aaron's call of 2026-12-11 (Arugula #2148): on two joins, each turn
    /// of his came from the worker twice, a few ms apart, and both went in
    /// one post. Replayed as the worker said them, each line posts once;
    /// someone talking over him, his next turn, and a pause still post.
    #[test]
    fn a_line_heard_on_two_joins_posts_once() {
        let said = |id: &str, text: &str, at: u64, end: u64| {
            let line = json!({ "type": "item", "item": { "kind": "line", "speaker": { "kind": "account", "id": id },
                "name": "Ada", "text": text, "at": at, "end": end } });
            match serde_json::from_str::<Said>(&line.to_string()).unwrap() {
                Said::Item { item } => item,
                other => panic!("{other:?}"),
            }
        };
        let pause = TranscriptItem::Paused(CallPause {
            by: CallSpeaker { kind: "account".into(), id: "a".into() },
            name: "Ada".into(),
            at: 1,
        });
        let t0 = Instant::now();
        let (mut heard, mut b) = (Heard::default(), Batch::default());
        for item in [
            said("a", "Let's start with the loader.", 1_000, 4_000),
            said("a", "Let's start with the loader.", 1_030, 4_060),
            said("j", "Sure.", 1_500, 3_500),
            said("a", "Let's start with the loaders.", 980, 3_900),
            said("a", "Then the warehouse.", 4_200, 6_000),
            said("a", "Then the warehouse.", 4_210, 6_020),
            pause.clone(),
            pause,
        ] {
            if heard.first(&item) {
                b.push(item, t0);
            }
        }
        let texts: Vec<_> = b
            .take()
            .into_iter()
            .map(|i| match i {
                TranscriptItem::Line(l) => l.text,
                _ => "(paused)".into(),
            })
            .collect();
        assert_eq!(texts, ["Let's start with the loader.", "Sure.", "Then the warehouse.", "(paused)", "(paused)"]);

        // One join cut a turn in two, the other heard it whole: the parts post.
        let mut heard = Heard::default();
        assert!(heard.first(&said("a", "So.", 7_000, 8_000)));
        assert!(!heard.first(&said("a", "So. The gantry.", 7_000, 9_500)), "the whole, again");
        assert!(heard.first(&said("a", "The gantry.", 8_600, 9_500)));
        assert!(heard.first(&said("a", "Next.", 9_400, 11_000)), "a little overlap is the next turn");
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
        assert!(matches!(people, Said::People { .. }));
        let leaving: Said = serde_json::from_str(r#"{"type": "leaving", "why": "empty"}"#).unwrap();
        assert!(matches!(leaving, Said::Leaving { why } if why == "empty"));
    }

    /// A talker's messages read as `talker.py` writes them.
    #[test]
    fn the_talkers_lines_read() {
        let read: Said =
            serde_json::from_str(r#"{"type": "talker.read", "id": "r1", "tool": "notes", "args": {}}"#).unwrap();
        let Said::TalkerRead { ask } = read else { panic!("{read:?}") };
        assert_eq!(ask["id"], "r1");
        assert_eq!(ask["tool"], "notes");
        let act: Said = serde_json::from_str(
            r#"{"type": "talker.act", "id": "a1", "request": "File it", "reading": "", "who": {"kind": "account", "id": "a"}, "name": "Ada", "said": "Chief, file it."}"#,
        )
        .unwrap();
        let Said::TalkerAct { ask } = act else { panic!("{act:?}") };
        assert_eq!((&ask["id"], &ask["who"]["id"]), (&json!("a1"), &json!("a")));
        // A step word moving the call's guided session (Arugula #2242).
        let moved: Said = serde_json::from_str(
            r#"{"type": "talker.guided", "id": "g1", "guided": "gds_1", "move": {"op": "next", "from": "a2", "key": "a:1700:next", "at": 1700}}"#,
        )
        .unwrap();
        let Said::TalkerGuided { ask } = moved else { panic!("{moved:?}") };
        assert_eq!((&ask["guided"], &ask["move"]["op"]), (&json!("gds_1"), &json!("next")));
        assert!(TALKER.contains(r#""type": "talker.guided", "id": mid"#), "the talker says talker.guided");
        assert!(SCRIPT.contains(r#"kind == "talker.guided.done""#), "the worker hands its answer on");
        let talking: Said = serde_json::from_str(r#"{"type": "talking", "llm": "cli", "speaker": "say"}"#).unwrap();
        assert!(matches!(talking, Said::Talking { text_only: None }));
        // A talker with no speaker says why (Arugula #2102).
        let mute: Said = serde_json::from_str(
            r#"{"type": "talking", "llm": "cli", "speaker": "none", "text_only": "Chief can't speak on geek (no voice engine for Linux yet), so its replies show here as text."}"#,
        )
        .unwrap();
        assert!(matches!(mute, Said::Talking { text_only: Some(l) } if l.contains("can't speak on geek")));
        assert!(SCRIPT.contains(r#""text_only": t.text_only"#), "the worker says why with talking");
        let failed: Said = serde_json::from_str(r#"{"type": "talker.text_only", "text": "Chief can't speak on dust (its voice engine didn't load), so its replies show here as text."}"#).unwrap();
        assert!(matches!(failed, Said::TalkerTextOnly { text } if text.contains("didn't load")));
        assert!(TALKER.contains(r#""type": "talker.text_only""#), "the talker says talker.text_only");
        let people: Said =
            serde_json::from_str(r#"{"type": "people", "people": [{"kind": "account", "id": "a", "name": "Ada"}]}"#)
                .unwrap();
        assert!(matches!(people, Said::People { people } if people.len() == 1));
    }

    /// `talker.start` hands the worker the character's call token, and no
    /// credential of control's; its pack follows as `talker.pack`, for the
    /// same talk (Arugula #2284).
    #[test]
    fn talker_start_carries_the_token_and_the_pack_follows() {
        let ticket = ChatCallTicket {
            url: "wss://lk.test".into(),
            room: "arugula-x".into(),
            token: "lk-character".into(),
            identity: "character:chr_1:00".into(),
            // What control names it: the chief of staff's title (#2054).
            name: "Chief of staff".into(),
            expires_at: 1,
            transcribed: true,
        };
        let template = arugula_proto::characters::template("cos").expect("the chief of staff's template");
        let ask = CallTalkAsk {
            room: "ch_general".into(),
            lease: "cwk_2".into(),
            character: "chr_1".into(),
            zone: "team:t".into(),
            session: "Chief of staff".into(),
            voice: Some("kokoro:bm_george".into()),
            by: "acc_a".into(),
            hint: vec![],
            paused: None,
        };
        let pack = json!({ "prefix": "You're Chief.", "tokens": 4, "tools": [{ "name": "notes" }] });
        let start = talker_start(3, &ticket, template, [&template.title, &template.spoken], &ask, "acc_a", "geek");
        assert_eq!(start["type"], "talker.start");
        assert_eq!(
            (&start["url"], &start["token"], &start["name"]),
            (&json!("wss://lk.test"), &json!("lk-character"), &json!("Chief of staff"))
        );
        assert_eq!(start["claude"], json!(summary::claude().to_string_lossy()), "found as the summary finds it");
        assert_eq!(start["names"], json!(["Chief of staff", "Chief"]), "its title and the name it's called by");
        assert_eq!((&start["character"], &start["owner"]), (&json!("chr_1"), &json!("acc_a")));
        assert_eq!(start["machine"], "geek", "for \"can't speak on geek\" (Arugula #2102)");
        assert_eq!(start["voice"], template.voice_of(Some("kokoro:bm_george")));
        assert_eq!((&start["talk"], &start["pack_later"]), (&json!(3), &json!(true)));
        assert!(start.get("prefix").is_none(), "its pack comes after it joins");
        let pack = talker_pack(3, &pack);
        assert_eq!((&pack["type"], &pack["talk"]), (&json!("talker.pack"), &json!(3)));
        assert_eq!((&pack["prefix"], &pack["tools"]), (&json!("You're Chief."), &json!([{ "name": "notes" }])));
        let keys: Vec<&String> = start.as_object().unwrap().keys().collect();
        assert!(keys.iter().all(|k| !k.contains("credential") && !k.contains("key")), "{keys:?}");

        // A board's lead (Arugula #2140): named for its board, "Lead" heard
        // too, in its own voice.
        let lead = lead_config();
        let c = on_calls(&Characters::default(), &lead).unwrap();
        let ask = CallTalkAsk { voice: None, session: "Voice calls".into(), ..ask };
        let start = talker_start(1, &ticket, c.template, c.names(), &ask, "acc_a", "geek");
        assert_eq!(start["names"], json!(["Voice calls lead", "Lead"]));
        assert_eq!(start["voice"], "kokoro:am_michael");
    }

    /// A board's lead's agent block, as [`crate::characters::keep_lead`]
    /// leaves it: no session or character of its own.
    fn lead_config() -> Value {
        let row = json!({
            "id": "chr_lead", "template": "lead", "zone": "team:t", "project": "prj_9",
            "session": "Voice calls", "board": "brd_1", "name": "Voice calls lead",
        });
        json!({ "agent": "claude", "title": "Voice calls", "call_character": row })
    }

    /// A board's lead in an agent block is the `lead` character control
    /// named on a call in its board's channel (Arugula #2140): by the row
    /// its block keeps, or the one this daemon learned, and only that one.
    #[test]
    fn a_running_board_lead_is_the_character_control_named() {
        use crate::characters::{CallRow, Row};
        let ask = |character: &str, session: &str| CallTalkAsk {
            room: "ob_board".into(),
            character: character.into(),
            zone: "team:t".into(),
            session: session.into(),
            ..Default::default()
        };
        let none = Characters::default();
        let config = lead_config();
        assert!(runs_session(&config, " Voice calls "), "its session is its call character's");
        assert!(!runs_session(&config, "Voice calls lead"));
        let c = is_character(&none, Some(&config), &ask("chr_lead", "Voice calls")).unwrap();
        assert_eq!(c.template, arugula_proto::characters::lead());
        assert_eq!((c.session.as_str(), c.project.as_str()), ("Voice calls", "prj_9"));
        assert_eq!(c.row, Some(("chr_lead".into(), "team:t".into())));
        assert_eq!(is_character(&none, Some(&config), &ask("chr_cos", "Voice calls")).unwrap_err(), NOT_IT);
        // Learned since: a new lead row for the session comes first.
        let here = Characters::default();
        here.learn_call(CallRow {
            row: Row { id: "chr_2".into(), template: "lead".into(), zone: "team:t".into(), project: "prj_9".into() },
            session: "Voice calls".into(),
            board: "brd_2".into(),
            name: "Other lead".into(),
        });
        let c = is_character(&here, Some(&config), &ask("chr_2", "Voice calls")).unwrap();
        assert_eq!(c.names(), ["Other lead", "Lead"]);
        // A block with none is no character on a call.
        let plain = json!({ "agent": "claude", "title": "Voice calls" });
        assert_eq!(is_character(&none, Some(&plain), &ask("chr_lead", "Voice calls")).unwrap_err(), NOT_IT);
    }

    /// A talker session that's never asked anything.
    struct Idle;

    impl TalkerSession for Idle {
        fn acting(&self) -> Acting {
            unreachable!()
        }
        fn pack<'a>(&'a self, _: &'a App) -> BoxFuture<'a, Result<Value, String>> {
            unreachable!()
        }
        fn read<'a>(&'a self, _: &'a App, _: Value) -> BoxFuture<'a, Value> {
            unreachable!()
        }
        fn act<'a>(&'a self, _: &'a App, _: Value) -> BoxFuture<'a, Value> {
            unreachable!()
        }
        fn reply<'a>(&'a self, _: &'a App, _: i64, _: i64) -> BoxFuture<'a, Option<(String, i64)>> {
            unreachable!()
        }
        fn note<'a>(&'a self, _: &'a App, _: i64, _: &'a str) -> BoxFuture<'a, Result<(), String>> {
            unreachable!()
        }
        fn guided<'a>(&'a self, _: &'a App, _: Value) -> BoxFuture<'a, Value> {
            unreachable!()
        }
        fn guided_now<'a>(&'a self, _: &'a App) -> BoxFuture<'a, Option<Value>> {
            unreachable!()
        }
    }

    /// `calls.voice` (Arugula #2057) goes down as `talker.voice` with the
    /// voice as `talker.start` gives it, to that character's talker only.
    #[test]
    fn a_voice_change_goes_down_to_its_talker() {
        let template = arugula_proto::characters::template("cos").expect("the chief of staff's template");
        let on = On { n: 1, session: Arc::new(Idle), character: "chr_1".into(), template };
        let ask = |character: &str, voice: Option<&str>| CallVoiceAsk {
            room: "ch_general".into(),
            lease: "cwk_2".into(),
            character: character.into(),
            voice: voice.map(Into::into),
        };
        assert_eq!(
            talker_voice(Some(&on), &ask("chr_1", Some("kokoro:af_heart"))),
            Some(json!({ "type": "talker.voice", "voice": "kokoro:af_heart" }))
        );
        assert_eq!(
            talker_voice(Some(&on), &ask("chr_1", None)),
            Some(json!({ "type": "talker.voice", "voice": template.voice })),
            "none: its template's again"
        );
        assert_eq!(
            talker_voice(Some(&on), &ask("chr_1", Some("kokoro:nope"))).map(|m| m["voice"].clone()),
            Some(json!(template.voice_of(Some("kokoro:nope")))),
            "one the registry refuses is its template's, as at join"
        );
        assert_eq!(talker_voice(Some(&on), &ask("chr_2", Some("kokoro:af_heart"))), None, "another character's");
        assert_eq!(talker_voice(None, &ask("chr_1", Some("kokoro:af_heart"))), None, "no talker on");
        // A board's lead goes back to its own voice, not Chief's (#2140).
        let lead = arugula_proto::characters::lead();
        let on = On { n: 1, session: Arc::new(Idle), character: "chr_lead".into(), template: lead };
        assert_eq!(
            talker_voice(Some(&on), &ask("chr_lead", None)),
            Some(json!({ "type": "talker.voice", "voice": "kokoro:am_michael" }))
        );
    }

    /// `calls.voice` reaches the call's worker under its lease, and only
    /// it; it's done either way.
    #[test]
    fn a_voice_change_reaches_the_worker_under_its_lease() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let room = "ch_voice_2057";
        RUNNING.lock().unwrap().insert(room.into(), ("cwk_v".into(), tx));
        let ask = |lease: &str| CallVoiceAsk {
            room: room.into(),
            lease: lease.into(),
            character: "chr_1".into(),
            voice: Some("kokoro:af_heart".into()),
        };
        assert!(matches!(voice(&ask("cwk_old")), OpAnswer::Done { .. }));
        assert!(rx.try_recv().is_err(), "another lease's worker isn't told");
        assert!(matches!(voice(&ask("cwk_v")), OpAnswer::Done { .. }));
        assert!(matches!(rx.try_recv(), Ok(Down::Voice(a)) if a == ask("cwk_v")));
        RUNNING.lock().unwrap().remove(room);
        assert!(matches!(voice(&ask("cwk_v")), OpAnswer::Done { .. }), "no call here: done");
    }

    /// The talker's own tests (`talker.py test`: the name gate, the
    /// follow-up window, push-to-ask, the NO check and the reply loop, with
    /// a fake LLM and speaker), where there's a Python to run them.
    #[cfg(unix)]
    #[test]
    fn the_talkers_own_tests_pass() {
        let Ok(out) = std::process::Command::new("python3").arg("-c").arg("pass").output() else { return };
        if !out.status.success() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("arugula-talker-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("talker.py");
        std::fs::write(&path, TALKER).unwrap();
        // Beside it, the worker: its `quiet` runs too, with its packages stubbed.
        std::fs::write(dir.join("transcriber.py"), SCRIPT).unwrap();
        let out = std::process::Command::new("python3").arg(&path).arg("test").output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// The talker's turn model (Arugula #2068), with the worker's own
    /// packages, as `uv` runs it under launchd: a bare `PATH` and `HOME`.
    /// It loads (fetching it the first time), calls #2064's lines as they
    /// are with `dangling`, and guesses in milliseconds. Ignored, as it
    /// fetches the worker's packages and the model: `cargo test -p
    /// arugula-daemon the_turn_model -- --ignored`.
    #[cfg(unix)]
    #[test]
    #[ignore = "fetches the worker's packages and the turn model"]
    fn the_turn_model_hears_the_spikes_lines() {
        let Some(uv) = uv() else { return };
        let dir = std::env::temp_dir().join(format!("arugula-eou-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("talker.py"), TALKER).unwrap();
        std::fs::write(dir.join("transcriber.py"), SCRIPT).unwrap();
        let out = std::process::Command::new(uv)
            .args(["run", "--quiet", "--script"])
            .arg(dir.join("transcriber.py"))
            .arg("eou")
            .env_clear()
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .env("HOME", std::env::var_os("HOME").unwrap_or_default())
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// What the talker a real `talker.start` for the chief of staff begins
    /// says to `lines`, each its owner's (`talker.py talk`), with its
    /// environment cleared but a bare `PATH`, as launchd runs the daemon,
    /// and `home` (#2054). `claude`: what the daemon passes as it.
    #[cfg(unix)]
    fn talk(home: &Path, claude: &str, lines: &[&str]) -> Option<Vec<String>> {
        use std::io::Write as _;
        let python = ["/usr/bin/python3", "/usr/local/bin/python3", "/opt/homebrew/bin/python3"]
            .into_iter()
            .find(|p| Path::new(p).is_file())?;
        let ticket = ChatCallTicket {
            url: "wss://lk.test".into(),
            room: "arugula-x".into(),
            token: "lk-character".into(),
            identity: "character:chr_1:00".into(),
            name: "Chief of staff".into(),
            expires_at: 1,
            transcribed: true,
        };
        let template = arugula_proto::characters::template("cos").expect("the chief of staff's template");
        let ask = CallTalkAsk {
            room: "ch_general".into(),
            lease: "cwk_2".into(),
            character: "chr_1".into(),
            zone: "team:t".into(),
            session: "Chief of staff".into(),
            voice: None,
            by: "acc_a".into(),
            hint: vec![],
            paused: None,
        };
        let names = [template.title.as_str(), template.spoken.as_str()];
        let mut start = talker_start(1, &ticket, template, names, &ask, "acc_a", "geek");
        start["claude"] = json!(claude);
        let pack = talker_pack(1, &json!({ "prefix": "You're Chief." }));
        let path = home.join("talker.py");
        std::fs::write(&path, TALKER).unwrap();
        let mut child = std::process::Command::new(python)
            .arg(&path)
            .arg("talk")
            .env_clear()
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .env("HOME", home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let ask = json!({ "start": start, "pack": pack, "lines": lines }).to_string();
        child.stdin.take().unwrap().write_all(ask.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let said: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap();
        Some(said.iter().filter_map(|m| m["item"]["text"].as_str().map(String::from)).collect())
    }

    /// A stand-in for Claude Code's `claude -p`: one streamed answer, a
    /// `SAY` line (#2062).
    #[cfg(unix)]
    fn fake_claude(path: &Path) {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let delta = json!({ "type": "stream_event", "event": { "type": "content_block_delta",
            "delta": { "type": "text_delta", "text": "SAY I hear you." } } });
        std::fs::write(path, format!("#!/bin/sh\nread line\necho '{delta}'\necho '{{\"type\":\"result\"}}'\n"))
            .unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// The talker the daemon starts answers "Chief, …" end to end (#2054):
    /// with control's and the template's real names, under launchd's bare
    /// `PATH`, by the `claude` the daemon passes or where its installer puts
    /// it; and a line not said to it gets no answer.
    #[cfg(unix)]
    #[test]
    fn the_talker_answers_chief_under_a_bare_path() {
        let lines = ["Are you able to hear me?", "Chief, are you able to hear me?"];
        let dir = std::env::temp_dir().join(format!("arugula-talk-{}", std::process::id()));
        // The daemon's pick, with nothing in the talker's home.
        let pick = dir.join("bin").join("claude");
        fake_claude(&pick);
        let home = dir.join("a");
        std::fs::create_dir_all(&home).unwrap();
        let Some(said) = talk(&home, &pick.to_string_lossy(), &lines) else { return };
        assert_eq!(said, ["I hear you."], "the daemon's claude");
        // None found by the daemon (it passes the bare name): the installer's place.
        let home = dir.join("b");
        fake_claude(&home.join(".local/bin/claude"));
        let said = talk(&home, "claude", &lines).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(said, ["I hear you."], "~/.local/bin/claude");
    }

    /// With no `claude` anywhere, the talker says so once on the call,
    /// never nothing (#2054), and hands each turn to its session (#2271).
    #[cfg(unix)]
    #[test]
    fn the_talker_says_once_when_it_has_no_model() {
        let home = std::env::temp_dir().join(format!("arugula-talk-none-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let said = talk(&home, "claude", &["Chief, can you hear me?", "Chief, are you there?"]);
        let _ = std::fs::remove_dir_all(&home);
        let Some(said) = said else { return };
        assert_eq!(said, ["My model has stopped answering, so I'll answer in the thread instead.", "One sec."]);
    }

    /// Two calls at once each keep their own worker log.
    #[test]
    fn each_call_has_its_own_worker_log() {
        assert_eq!(log_name("dm_6d9fe4bf438b64d4"), "transcriber-dm_6d9fe4bf438b64d4.log");
        assert_ne!(log_name("ob_1"), log_name("ob_2"));
        assert_eq!(log_name("../x"), "transcriber-x.log", "never a path");
    }

    /// The worker imports its talker from beside it.
    #[test]
    fn the_worker_imports_its_talker() {
        assert!(SCRIPT.contains("import talker as talking"));
        assert!(TALKER.contains(r#"PTT_TOPIC = "ptt""#));
    }

    /// The script says the topics the page uses.
    #[test]
    fn the_worker_uses_the_pages_topics() {
        assert!(SCRIPT.contains(r#"CONTROL_TOPIC = "transcript.control""#));
        assert!(SCRIPT.contains(r#"LINES_TOPIC = "lk.transcription""#));
    }

    /// Arugula #2040: Aaron's chief of staff, a legacy name started before
    /// characters (no row here, none in its config), joins as the row
    /// control named in each room of its project's zone: a team channel, its staff room
    /// and an issue thread; so does one started with its row, after a
    /// restart (its row kept in its config) and as learned.
    #[test]
    fn a_running_chief_of_staff_is_the_character_control_named() {
        use crate::characters::Row;
        const LEGACY: &str = "Chief of staff · prj_3e5d802cb4b08d43074df6c32f5344c1";
        let ask = |room: &str, session: &str, zone: &str| CallTalkAsk {
            room: room.into(),
            character: "chr_1".into(),
            zone: zone.into(),
            session: session.into(),
            ..Default::default()
        };
        let none = Characters::default();
        let legacy = json!({ "session": LEGACY, "character": null, "title": "Chief of staff · Arugula" });
        for room in ["ob_team_channel", "ob_staff", "iss_thread"] {
            let c = is_character(&none, Some(&legacy), &ask(room, LEGACY, "team:t")).unwrap();
            assert_eq!(c.session, LEGACY, "{room}");
            assert_eq!(c.row, Some(("chr_1".into(), "team:t".into())), "{room}: its talker's pack goes by it");
        }
        // Started with its row: a restarted daemon finds it in the config.
        let kept = json!({ "id": "chr_1", "template": "cos", "zone": "team:t", "project": "prj_9" });
        let started = json!({ "session": LEGACY, "character": kept });
        for room in ["ob_team_channel", "ob_staff", "iss_thread"] {
            assert!(is_character(&none, Some(&started), &ask(room, LEGACY, "team:t")).is_ok(), "{room}");
        }
        // A personal zone's, by its chr_ name, learned at its start.
        let mine = "Chief of staff · chr_1";
        let here = Characters::default();
        let row = Row { id: "chr_1".into(), template: "cos".into(), zone: "account:a".into(), project: "prj_p".into() };
        here.learn(mine, row);
        assert!(is_character(&here, Some(&json!({ "session": mine })), &ask("ob_staff", mine, "account:a")).is_ok());
    }

    /// Arugula #2236: one machine runs a person's personal chief of staff
    /// (its row, in their account's zone) and their project's (a legacy
    /// name), both their one `cos` character. A call in the project's
    /// staff room brings on the project's session, whose talker's posts
    /// are then its own; one in the personal staff room brings on the
    /// personal one; neither session talks in the other's zone.
    #[test]
    fn a_staff_rooms_call_brings_on_that_rooms_chief_of_staff() {
        use crate::characters::{Row, runs_session};
        const TEAM: &str = "Chief of staff · prj_3e5d802cb4b08d43074df6c32f5344c1";
        const MINE: &str = "Chief of staff · chr_1";
        let here = Characters::default();
        let row = Row { id: "chr_1".into(), template: "cos".into(), zone: "account:a".into(), project: "prj_p".into() };
        let blocks = [json!({ "session": MINE, "character": row }), json!({ "session": TEAM, "character": null })];
        let ask = |room: &str, session: &str, zone: &str| CallTalkAsk {
            room: room.into(),
            character: "chr_1".into(),
            zone: zone.into(),
            session: session.into(),
            ..Default::default()
        };
        // As `here()` finds it: the block running the session control named.
        let talk = |a: &CallTalkAsk| is_character(&here, blocks.iter().find(|b| runs_session(b, &a.session)), a);

        let personal = talk(&ask("dm_personal", MINE, "account:a")).unwrap();
        assert_eq!(personal.session, MINE);
        assert_eq!(here.talker(TEAM), None, "the personal room's call brings on no project session");

        let team = talk(&ask("dm_team", TEAM, "team:t")).unwrap();
        assert_eq!(team.session, TEAM);
        assert_eq!(team.row, Some(("chr_1".into(), "team:t".into())));
        assert_eq!(here.talker(TEAM).as_deref(), Some("chr_1"), "its talker's posts are its own");
        assert_eq!(here.talker(MINE), None, "the personal session has its row");

        // The personal session never talks in the team's zone.
        assert_eq!(talk(&ask("dm_team", MINE, "team:t")).unwrap_err(), NOT_IT);
    }

    /// When it can't join, the bar says why and what to do.
    #[test]
    fn a_character_that_cant_join_says_what_to_do() {
        let none = Characters::default();
        let kept = json!({ "id": "chr_1", "template": "cos", "zone": "team:t", "project": "prj_9" });
        let s = "Chief of staff · chr_1";
        let ask = |character: &str, zone: &str| CallTalkAsk {
            character: character.into(),
            zone: zone.into(),
            session: s.into(),
            ..Default::default()
        };
        // Not running here: start it first.
        assert_eq!(is_character(&none, None, &ask("chr_1", "team:t")).unwrap_err(), NOT_RUNNING);
        // Another character's, or the same one's in another zone.
        let config = json!({ "session": s, "character": kept });
        assert_eq!(is_character(&none, Some(&config), &ask("chr_2", "team:t")).unwrap_err(), NOT_IT);
        assert_eq!(is_character(&none, Some(&config), &ask("chr_1", "account:a")).unwrap_err(), NOT_IT);
        // A session that's no character's.
        let plain = json!({ "session": "billing" });
        assert_eq!(is_character(&none, Some(&plain), &ask("chr_1", "team:t")).unwrap_err(), NOT_IT);
        for why in [NOT_RUNNING, NOT_IT] {
            assert!(!why.contains("zone") && why.contains("add it again"), "{why}");
        }
    }

    /// A refusal the quick check makes is `calls.talk`'s `Cant`, at once
    /// (Arugula #2083, #2088).
    #[tokio::test(start_paused = true)]
    async fn a_zone_refusal_is_cant_at_once() {
        let why = "the call's room dm_home isn't in this character's zone";
        let t0 = tokio::time::Instant::now();
        assert_eq!(checked(async { Err(why.to_owned()) }, TALK_CHECK).await.unwrap_err(), why);
        assert_eq!(t0.elapsed(), Duration::ZERO, "no wait");
        assert_eq!(checked(async { Ok(()) }, TALK_CHECK).await, Ok(true), "its zone confirmed");
    }

    /// A talker joins before its pack is read (Arugula #2284), so it gets
    /// its token only once its zone is the call's: a zone the quick check
    /// didn't confirm is checked again, and refused, it never joins.
    #[tokio::test(start_paused = true)]
    async fn a_refused_zone_never_joins() {
        let why = "the call's room dm_home isn't in this character's zone";
        let token = || async { Ok::<_, String>("lk-character") };
        assert_eq!(zoned_token(false, async { Err(why.to_owned()) }, token()).await, Err(why.to_owned()));
        assert_eq!(zoned_token(false, async { Ok(()) }, token()).await, Ok("lk-character"));
        // Confirmed already: not checked again.
        assert_eq!(zoned_token(true, std::future::pending(), token()).await, Ok("lk-character"));
        // A check that timed out is no confirmation.
        assert_eq!(checked(std::future::pending(), TALK_CHECK).await, Ok(false));
    }

    /// A talker whose worker takes 10 seconds to start: `calls.talk` is
    /// Done within control's wait, and the talker joins once it's up, with
    /// no limit (Arugula #2088). Its pack, read alongside, comes after
    /// it's on, as its own `talker.pack` (Arugula #2284).
    #[tokio::test(start_paused = true)]
    async fn a_slow_start_is_done_at_once_and_joins_later() {
        let t0 = tokio::time::Instant::now();
        // A check that can't finish (control slow to answer) is passed.
        assert_eq!(checked(std::future::pending(), TALK_CHECK).await, Ok(false));
        assert!(t0.elapsed() < Duration::from_secs(5), "under control's wait: {:?}", t0.elapsed());

        let template = arugula_proto::characters::template("cos").expect("the chief of staff's template");
        let (back, mut came) = mpsc::unbounded_channel();
        let start = json!({ "type": "talker.start", "character": "chr_1" });
        let on = On { n: 1, session: Arc::new(Idle), character: "chr_1".into(), template };
        let begun = start.clone();
        bring_on(1, &back, async move {
            tokio::time::sleep(Duration::from_secs(10)).await;
            let pack: PackRead = Box::pin(async {
                tokio::time::sleep(Duration::from_secs(6)).await;
                Ok(json!({ "prefix": "You're Chief.", "tokens": 4 }))
            });
            Ok((on, begun, pack))
        });
        tokio::time::sleep(Duration::from_secs(9)).await;
        assert!(came.try_recv().is_err(), "still starting");
        let Some(Back::Begun(n, c)) = came.recv().await else { panic!("not begun") };
        assert!(t0.elapsed() >= Duration::from_secs(10));
        let mut talker = None;
        match ready(n, 1, c, &mut talker) {
            Came::Tell(msg) => assert_eq!(msg, start),
            other => panic!("{other:?}"),
        }
        assert_eq!(talker.as_ref().map(|t| t.character.as_str()), Some("chr_1"), "it's on");
        assert!(came.try_recv().is_err(), "on before its pack");
        let Some(Back::Packed(n, p)) = came.recv().await else { panic!("no pack") };
        assert!(t0.elapsed() >= Duration::from_secs(16));
        match packed(n, talker.as_ref(), p) {
            Came::Tell(msg) => {
                assert_eq!((&msg["type"], &msg["talk"]), (&json!("talker.pack"), &json!(1)));
                assert_eq!(msg["prefix"], "You're Chief.");
            }
            other => panic!("{other:?}"),
        }
    }

    /// A talker whose token fails never joins, and its pack read is let go
    /// unsent (Arugula #2284).
    #[tokio::test(start_paused = true)]
    async fn a_failed_begin_sends_no_pack() {
        let (back, mut came) = mpsc::unbounded_channel();
        bring_on(1, &back, async { Err("its token: 403".to_owned()) });
        let Some(Back::Begun(1, Err(why))) = came.recv().await else { panic!("not failed") };
        assert_eq!(why, "its token: 403");
        drop(back);
        assert!(came.recv().await.is_none(), "nothing after it");
    }

    /// A pack is the talker's that's on: one for an earlier talk is
    /// dropped, and one that failed takes it off the call and says why
    /// (Arugula #2284).
    #[test]
    fn a_pack_is_its_own_talkers() {
        let template = arugula_proto::characters::template("cos").expect("the chief of staff's template");
        let on = On { n: 2, session: Arc::new(Idle), character: "chr_1".into(), template };
        let pack = || Ok(json!({ "prefix": "You're Chief." }));
        assert!(matches!(packed(2, None, pack()), Came::Stale), "no talker on");
        assert!(matches!(packed(1, Some(&on), pack()), Came::Stale), "an earlier talk's");
        assert!(matches!(packed(2, Some(&on), pack()), Came::Tell(m) if m["talk"] == 2));
        let refused = Err("the call's room ch_x isn't in this character's zone".to_owned());
        assert!(matches!(packed(2, Some(&on), refused), Came::Failed(why) if why.contains("zone")));
        assert!(TALKER.contains("def packed(self, msg)"), "the talker takes talker.pack");
        assert!(SCRIPT.contains(r#"kind == "talker.pack""#), "the worker hands it on");
    }

    /// A talker that fails after `calls.talk` answered is said in the call,
    /// unless a later talk or a quiet took its place (Arugula #2088).
    #[test]
    fn a_late_failure_is_surfaced() {
        let mut talker = None;
        let failed = || Err("its token: timed out".to_owned());
        match ready(2, 2, failed(), &mut talker) {
            Came::Failed(why) => assert!(why.contains("token"), "{why}"),
            other => panic!("{other:?}"),
        }
        assert!(matches!(ready(1, 2, failed(), &mut talker), Came::Stale));
        assert!(talker.is_none());
        // The worker's own join failing is its own word, not a log line.
        let said: Said =
            serde_json::from_str(r#"{"type":"talker.failed","error":"the talker didn't join: x"}"#).unwrap();
        assert!(matches!(said, Said::TalkerFailed { error } if error.contains("didn't join")));
        assert!(SCRIPT.contains(r#"{"type": "talker.failed""#), "the worker says talker.failed");
    }

    /// A talker that couldn't join is taken off the call in control, under
    /// the lease and by the key control asked it on, so the bar offers Add
    /// again (Arugula #2090).
    #[test]
    fn a_late_failure_takes_the_character_off() {
        let off = CallCharacterOff { lease: "cwk_2".into(), character: "chr_1".into() };
        let (method, path, body) = character_off("ch_general", &off);
        assert_eq!(method, reqwest::Method::DELETE);
        assert_eq!(path, "/api/daemon/chat/rooms/ch_general/call/character");
        assert_eq!(body, json!({ "lease": "cwk_2", "character": "chr_1" }));
    }

    /// A call's hand-offs are watched by one watch (Arugula #2187, #2290):
    /// Aaron's call of Dec 14, where 1164 and what was added to it (1165)
    /// had a watch, and 1171 another, both reading the call's thread, and
    /// both said 1172. Now 1171 joins the watch that's on, each reply
    /// answers the oldest still waiting, and once none is, it's let go; a
    /// hand-off after that, or after it was aborted, starts one of its own.
    #[test]
    fn a_calls_hand_offs_are_watched_once() {
        let w = Waiting::default();
        let first = Watch::start(&w, 1164).expect("the hand-off's watch");
        assert!(Watch::start(&w, 1164).is_none(), "the addition: read on by it");
        assert_eq!(Watch::answered(&w), (Some(1164), true), "1166: the addition is still to be answered");
        assert!(Watch::start(&w, 1171).is_none(), "another hand-off: read on by the one watch");
        assert_eq!(Watch::answered(&w), (Some(1164), true), "1172");
        assert_eq!(Watch::answered(&w), (Some(1171), false), "1176: all answered, let go");
        assert!(Watch::fresh(&w, Duration::from_secs(60)) && !Watch::fresh(&w, Duration::ZERO));
        let again = Watch::start(&w, 1175).expect("a hand-off after it was let go: a watch of its own");
        drop(first);
        assert!(Watch::start(&w, 1179).is_none(), "the old watch going leaves the new one on");
        drop(again);
        let last = Watch::start(&w, 1183).expect("aborted: let go, and what it waited for with it");
        assert_eq!(Watch::answered(&w), (Some(1183), false));
        drop(last);
    }

    /// A hand-off whose answer the call didn't hear is told so when the
    /// talker goes (Arugula #2271): a reply left unsaid, one still being
    /// said, or none yet; never one that was said.
    #[test]
    fn a_hand_offs_unsaid_answer_is_told() {
        let u = Unsaid::default();
        u.handed(41); // answered and said
        u.relayed(41, 42);
        u.said(42, true);
        u.handed(50); // answered, left to the thread
        u.relayed(50, 51);
        u.said(51, false);
        u.handed(60); // still out when it left
        u.handed(70); // its reply sent down, not yet said
        u.relayed(70, 71);
        u.handed(80); // said, then another reply there not said
        u.relayed(80, 81);
        u.said(81, true);
        u.relayed(80, 82);
        u.said(82, false);
        u.said(99, false); // none of its
        assert_eq!(u.take(), [50, 60, 70, 80]);
        assert!(u.take().is_empty(), "told once");
    }

    /// Aaron's call of Dec 14 (Arugula #2290): hand-off 1164's watch, still
    /// reading on for what was added to it (1165), and hand-off 1171's both
    /// read the session's reply at 1172 in the call's one thread. It goes
    /// down once, as the first watch's.
    #[test]
    fn a_reply_two_watches_read_goes_down_once() {
        let u = Unsaid::default();
        u.handed(1164);
        assert!(u.relayed(1164, 1166));
        u.said(1166, true);
        u.handed(1171);
        assert!(u.relayed(1171, 1172), "the first watch to read it says it");
        assert!(!u.relayed(1164, 1172), "the other's: never again");
        u.said(1172, true);
        assert!(!u.relayed(1171, 1172), "nor after it was said");
        assert!(u.take().is_empty(), "both heard");
    }

    /// The worker's `talker.said` is read as it's written.
    #[test]
    fn the_talkers_said_reads() {
        let said: Said = serde_json::from_str(r#"{"type":"talker.said","seq":42,"said":false}"#).unwrap();
        assert!(matches!(said, Said::TalkerSpoke { seq: 42, said: false }));
    }

    /// `leave_call` (Arugula #2230): only the talker's own session, and
    /// `end` only while its owner is alone on the call with it.
    #[test]
    fn a_talker_hangs_up_for_its_own_session_and_ends_only_its_owner_alone() {
        let c = Character {
            session: "cos".into(),
            template: arugula_proto::characters::cos(),
            project: "prj_1".into(),
            row: Some(("chr_1".into(), "team:t".into())),
            name: None,
            board: None,
        };
        let join =
            |kind: &str, id: &str| json!({ "kind": kind, "id": id, "name": "", "identity": format!("{kind}:{id}") });
        let alone =
            [join("account", "acc_a"), join("account", "acc_a"), join("character", "chr_1"), join("transcriber", "m")];
        assert_eq!(leaving(None, None, false, &alone, "acc_a").unwrap_err(), NO_TALKER);
        assert!(leaving(Some(&c), Some("cos"), true, &alone, "acc_a").unwrap().contains("ends"));
        assert!(leaving(Some(&c), None, true, &alone, "acc_a").is_ok(), "the owner's own call");
        assert!(leaving(Some(&c), Some("other"), false, &alone, "acc_a").unwrap_err().contains("not yours"));
        let jake = [alone.as_slice(), &[join("account", "acc_j")]].concat();
        assert!(leaving(Some(&c), Some("cos"), true, &jake, "acc_a").unwrap_err().contains("leave instead"));
        assert!(leaving(Some(&c), Some("cos"), false, &jake, "acc_a").unwrap().contains("goes on"));
        let lead = [alone.as_slice(), &[join("character", "chr_2")]].concat();
        assert!(leaving(Some(&c), Some("cos"), true, &lead, "acc_a").is_err(), "another character on");
        assert!(leaving(Some(&c), Some("cos"), true, &[join("account", "acc_j")], "acc_a").is_err(), "not its owner");
    }

    /// A talker that hung up says so (`quiet` {left}); one taken off, as before.
    #[test]
    fn quiet_says_whether_it_left_by_itself() {
        let left: Said = serde_json::from_str(r#"{"type":"quiet","left":true,"end":true}"#).unwrap();
        assert!(matches!(left, Said::Quiet { left: true }));
        let off: Said = serde_json::from_str(r#"{"type":"quiet"}"#).unwrap();
        assert!(matches!(off, Said::Quiet { left: false }));
        assert!(SCRIPT.contains(r#""talker.leave""#), "the worker reads talker.leave");
    }
}
