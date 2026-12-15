//! A guided session's screen recording, cut into a clip and a still around
//! each snag and note (Arugula #2244), on the machine that holds it.
//!
//! - **Told.** Its person says on the call bar that they're recording the
//!   screen here: control asks this machine (`guided.record`) and, once it
//!   has the job, marks the recording on the guided session. In the desktop
//!   app on a Mac, the app makes that recording itself, into [`folder`]
//!   with its start in its name (Arugula #2261). Or an agent
//!   here points at a file (`guided_session`'s `recording` move, [`watch`]).
//!   The job is a file under the state directory ([`DIR`]), so a restart
//!   picks it up again ([`start`]).
//! - **Waits.** It asks control what to clip
//!   ([`arugula_control_wire::guided::agent_room_guided_clips`]) every
//!   [`POLL`], which is refused while the guided session runs.
//! - **Finds the recording.** The file it was given, else the newest
//!   recording that covers the guided session in [`folder`] (Movies/Arugula),
//!   macOS's screenshot folder (⌘⇧5's "Save to", the Desktop unless set) or
//!   Movies. macOS writes a recording when it's stopped, so it waits up to
//!   [`FILE_WAIT`] after the end for one. Its real start is its file's:
//!   the time in its name, else its last write less its length
//!   ([`recorded`]).
//! - **Cuts** each clip ([`clip_span`]: 20 s before to 10 s after) at
//!   720p, H.264 with no sound, and a still at the entry's time: with
//!   `ffmpeg` when it's here, else macOS's own `avconvert` and `qlmanage`.
//! - **Sends** the still, then the clip naming it, to control, which keeps
//!   them with the card and, once filed, in the row's issue's thread. Only
//!   the clips and stills leave this machine, never the recording. When it
//!   can't, it says why ([`GuidedClipsNote`]), and the card shows it.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use arugula_control_wire::{
    forge::{GuidedRecordAsk, OpAnswer},
    guided::{
        CLIP_BODY_MAX, GuidedClipQuery, GuidedClipsNote, GuidedClipsWanted, agent_room_guided_clips,
        agent_room_guided_clips_note,
    },
    guided_card::clip_span,
};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::control::{CloudRefused, Control};

/// Where the jobs are kept, under the state directory: one file per guided
/// session.
pub const DIR: &str = "guided-clips";
/// How often a job asks control whether its guided session ended.
const POLL: Duration = Duration::from_secs(15);
/// How long after a guided session ends its recording may turn up: macOS
/// writes it once it's stopped.
const FILE_WAIT: Duration = Duration::from_secs(2 * 60 * 60);
/// How long a job lasts at most, from when it was made.
const JOB_MAX: Duration = Duration::from_secs(36 * 60 * 60);
/// A recording written this recently may still be being written.
const SETTLED: Duration = Duration::from_secs(5);
/// How long one cut may take.
const CUT_MAX: Duration = Duration::from_secs(5 * 60);
/// The widest a clip or still is, in pixels.
const WIDTH: u32 = 1280;
/// How many times a clip that failed is tried again before the job gives up.
const TRIES: u32 = 3;

/// A guided session's recording to clip, as kept here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub room: String,
    /// `gds_…`.
    pub session: String,
    /// When the recording was said to start, in ms since the epoch.
    pub at: u64,
    /// The recording's file, when it was given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// When the job was made, in ms since the epoch.
    pub made: u64,
}

/// The folder a recording for Arugula is saved to: `~/Movies/Arugula` on a
/// Mac, `~/Videos/Arugula` elsewhere.
pub fn folder() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(home.join(if cfg!(target_os = "macos") { "Movies" } else { "Videos" }).join("Arugula"))
}

/// What cuts clips here.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Cutter {
    Ffmpeg(PathBuf),
    /// macOS's own: `avconvert` cuts, `qlmanage` makes a still.
    Mac {
        avconvert: PathBuf,
        qlmanage: PathBuf,
    },
}

/// `name`, if it's here: on the daemon's `PATH`, or where Homebrew and the
/// system put it (a launchd daemon's `PATH` is short).
fn find(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from))
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

fn cutter() -> Option<Cutter> {
    if let Some(f) = find("ffmpeg") {
        return Some(Cutter::Ffmpeg(f));
    }
    if cfg!(target_os = "macos") {
        return Some(Cutter::Mac { avconvert: find("avconvert")?, qlmanage: find("qlmanage")? });
    }
    None
}

/// Whether this machine can cut a recording's clips: it lists
/// `guided.record` to control only then.
pub fn can() -> bool {
    cutter().is_some()
}

/// `guided.record`: keep the job and start on it. `cant` when nothing here
/// cuts clips.
pub fn record(control: &Arc<Control>, ask: GuidedRecordAsk) -> OpAnswer {
    if !can() {
        return OpAnswer::Cant { why: "this machine has nothing to cut clips with: install ffmpeg".into() };
    }
    let job = Job { room: ask.room, session: ask.session, at: ask.at, path: None, made: now_ms() };
    match watch(control, job) {
        Ok(()) => OpAnswer::Done { url: None, routed: None },
        Err(e) => OpAnswer::Failed { error: e },
    }
}

/// Keep `job` and start on it, in place of one for the same guided session.
pub fn watch(control: &Arc<Control>, job: Job) -> Result<(), String> {
    let dir = control.state_dir().join(DIR);
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't keep the job: {e}"))?;
    let file = dir.join(format!("{}.json", safe(&job.session)));
    std::fs::write(&file, serde_json::to_vec(&job).unwrap_or_default())
        .map_err(|e| format!("can't keep the job: {e}"))?;
    info!(session = job.session, "guided clips: watching for the recording");
    let control = control.clone();
    crate::task::spawn(async move { run(control, job, file).await });
    Ok(())
}

/// Start on the jobs a restart left.
pub fn start(control: Arc<Control>) {
    let Ok(read) = std::fs::read_dir(control.state_dir().join(DIR)) else { return };
    for e in read.flatten() {
        let file = e.path();
        if file.extension().is_none_or(|x| x != "json") {
            continue;
        }
        match std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Job>(&b).ok()) {
            Some(job) => {
                let control = control.clone();
                crate::task::spawn(async move { run(control, job, file).await });
            }
            None => {
                let _ = std::fs::remove_file(&file);
            }
        }
    }
}

/// A job, to its end: every clip sent, a note sent, or given up.
async fn run(control: Arc<Control>, job: Job, file: PathBuf) {
    let path = agent_room_guided_clips(&job.room, &job.session);
    let mut tries = 0;
    loop {
        if now_ms().saturating_sub(job.made) > JOB_MAX.as_millis() as u64 {
            warn!(session = job.session, "guided clips: gave up waiting");
            break;
        }
        let wanted = match control.cloud(Method::GET, &path, None).await {
            Ok(v) => match serde_json::from_value::<GuidedClipsWanted>(v) {
                Ok(w) => w,
                Err(e) => {
                    warn!(session = job.session, error = %e, "guided clips: control's answer didn't read");
                    break;
                }
            },
            // Still running, or its card is being made.
            Err(CloudRefused::Said { status: 409, .. }) => {
                tokio::time::sleep(POLL).await;
                continue;
            }
            Err(CloudRefused::Said { status, said, .. }) if (400..500).contains(&status) => {
                warn!(session = job.session, status, said, "guided clips: control won't have them");
                break;
            }
            Err(e) => {
                warn!(session = job.session, error = %e, "guided clips: control didn't answer");
                tokio::time::sleep(POLL).await;
                continue;
            }
        };
        let left: Vec<_> = wanted.entries.iter().filter(|e| !wanted.done.contains(&e.seq)).cloned().collect();
        if wanted.noted || left.is_empty() {
            break;
        }
        let given = job.path.clone().or_else(|| wanted.recording.path.clone()).map(PathBuf::from);
        let found = match &given {
            Some(p) => recorded(p).map(|r| (p.clone(), r)).ok_or_else(|| format!("{} isn't a recording", p.display())),
            None => pick(&places(), wanted.recording.at.min(wanted.started_at), wanted.ended_at).ok_or_else(missing),
        };
        let (video, rec) = match found {
            Ok(f) => f,
            Err(why) => {
                if now_ms().saturating_sub(wanted.ended_at) > FILE_WAIT.as_millis() as u64 || given.is_some() {
                    note(&control, &job, &why).await;
                    break;
                }
                tokio::time::sleep(POLL * 2).await;
                continue;
            }
        };
        let Some(cutter) = cutter() else {
            note(&control, &job, "Nothing on this machine cuts clips any more: install ffmpeg.").await;
            break;
        };
        let work = control.state_dir().join(DIR).join(safe(&job.session));
        let _ = std::fs::create_dir_all(&work);
        let mut failed = None;
        for e in &left {
            let Some(at_ms) = e.at.checked_sub(rec.start_ms) else { continue };
            let Some((from_ms, to_ms)) = clip_span(at_ms, Some(rec.length_ms)) else { continue };
            let q = GuidedClipQuery {
                seq: e.seq,
                part: String::new(),
                from_ms,
                to_ms,
                at_ms,
                recording_at: Some(rec.start_ms),
                still: None,
            };
            if let Err(why) = send(&control, &job, &cutter, &video, &work, q).await {
                warn!(session = job.session, seq = e.seq, error = why, "guided clips: a clip failed");
                failed = Some(why);
            }
        }
        let _ = std::fs::remove_dir_all(&work);
        match failed {
            None => {
                info!(session = job.session, clips = left.len(), "guided clips: sent");
                break;
            }
            Some(why) if tries + 1 >= TRIES => {
                note(&control, &job, &format!("Some clips couldn't be made from {}: {why}", name_of(&video))).await;
                break;
            }
            Some(_) => {
                tries += 1;
                tokio::time::sleep(POLL * 4).await;
            }
        }
    }
    let _ = std::fs::remove_file(&file);
}

/// Cut one clip and its still, and send both: the still first.
async fn send(
    control: &Control,
    job: &Job,
    cutter: &Cutter,
    video: &Path,
    work: &Path,
    mut q: GuidedClipQuery,
) -> Result<(), String> {
    let base = format!("{} {}", safe(&job.session), clock_name(q.at_ms));
    let still = cut_still(cutter, video, work, &base, q.at_ms).await?;
    let clip = cut_clip(cutter, video, work, &base, q.from_ms, q.to_ms).await?;
    let path = agent_room_guided_clips(&job.room, &job.session);
    q.part = "still".into();
    let bytes = std::fs::read(&still).map_err(|e| e.to_string())?;
    let f =
        control.cloud_bytes(Method::POST, &format!("{path}?{}", query(&q)), bytes).await.map_err(|e| e.to_string())?;
    q.part = "video".into();
    q.still = f["id"].as_str().map(str::to_owned);
    let bytes = std::fs::read(&clip).map_err(|e| e.to_string())?;
    if bytes.len() > CLIP_BODY_MAX {
        let mb = bytes.len() >> 20;
        return Err(format!("its clip is {mb} MB, past the {} MB control takes", CLIP_BODY_MAX >> 20));
    }
    control.cloud_bytes(Method::POST, &format!("{path}?{}", query(&q)), bytes).await.map_err(|e| e.to_string())?;
    Ok(())
}

/// Say why there are no clips, for the card.
async fn note(control: &Control, job: &Job, why: &str) {
    let body = serde_json::to_value(GuidedClipsNote { note: why.to_owned() }).unwrap_or_default();
    if let Err(e) =
        control.cloud(Method::POST, &agent_room_guided_clips_note(&job.room, &job.session), Some(&body)).await
    {
        warn!(session = job.session, error = %e, "guided clips: control didn't take the note");
    }
}

fn query(q: &GuidedClipQuery) -> String {
    let mut out = format!("seq={}&part={}&from_ms={}&to_ms={}&at_ms={}", q.seq, q.part, q.from_ms, q.to_ms, q.at_ms);
    if let Some(r) = q.recording_at {
        out.push_str(&format!("&recording_at={r}"));
    }
    if let Some(s) = &q.still {
        out.push_str(&format!(
            "&still={}",
            s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>()
        ));
    }
    out
}

/// A clip, `from_ms` to `to_ms` of `video`: an `.mp4`, 720p at most.
async fn cut_clip(
    cutter: &Cutter,
    video: &Path,
    work: &Path,
    base: &str,
    from_ms: u64,
    to_ms: u64,
) -> Result<PathBuf, String> {
    let out = work.join(format!("{base}.mp4"));
    let (from, len) = (secs(from_ms), secs(to_ms.saturating_sub(from_ms)));
    let mut cmd = match cutter {
        Cutter::Ffmpeg(ff) => {
            let mut c = tokio::process::Command::new(ff);
            c.args(["-nostdin", "-loglevel", "error", "-y", "-ss", &from, "-i"])
                .arg(video)
                .args(["-t", &len, "-vf", &scale(), "-c:v", "libx264", "-preset", "veryfast", "-crf", "28"])
                .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart", "-an"])
                .arg(&out);
            c
        }
        Cutter::Mac { avconvert, .. } => {
            let mut c = tokio::process::Command::new(avconvert);
            c.arg("--source").arg(video).arg("--output").arg(&out);
            c.args(["--preset", "Preset1280x720", "--start", &from, "--duration", &len, "--replace"]);
            c
        }
    };
    run_cmd(&mut cmd).await?;
    Ok(out)
}

/// A still of `video` at `at_ms`: a `.jpg` (ffmpeg) or a `.png` (macOS).
async fn cut_still(cutter: &Cutter, video: &Path, work: &Path, base: &str, at_ms: u64) -> Result<PathBuf, String> {
    match cutter {
        Cutter::Ffmpeg(ff) => {
            let out = work.join(format!("{base}.jpg"));
            let mut c = tokio::process::Command::new(ff);
            c.args(["-nostdin", "-loglevel", "error", "-y", "-ss", &secs(at_ms), "-i"])
                .arg(video)
                .args(["-frames:v", "1", "-vf", &scale(), "-q:v", "4"])
                .arg(&out);
            run_cmd(&mut c).await?;
            Ok(out)
        }
        // A tenth of a second from there, whose first frame QuickLook draws.
        Cutter::Mac { avconvert, qlmanage } => {
            let frame = work.join(format!("{base} frame.mp4"));
            let mut c = tokio::process::Command::new(avconvert);
            c.arg("--source").arg(video).arg("--output").arg(&frame);
            c.args(["--preset", "Preset1280x720", "--start", &secs(at_ms), "--duration", "0.1", "--replace"]);
            run_cmd(&mut c).await?;
            let mut c = tokio::process::Command::new(qlmanage);
            c.args(["-t", "-s", &WIDTH.to_string(), "-o"]).arg(work).arg(&frame);
            run_cmd(&mut c).await?;
            let made = work.join(format!("{base} frame.mp4.png"));
            made.is_file().then_some(made).ok_or_else(|| "QuickLook made no still".to_owned())
        }
    }
}

async fn run_cmd(cmd: &mut tokio::process::Command) -> Result<(), String> {
    cmd.stdin(std::process::Stdio::null()).kill_on_drop(true);
    let out = tokio::time::timeout(CUT_MAX, cmd.output())
        .await
        .map_err(|_| "cutting took too long".to_owned())?
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    Err(err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("it failed").trim().to_owned())
}

fn scale() -> String {
    format!("scale='min({WIDTH},iw)':-2")
}

/// Milliseconds as seconds, for a command line: `90.5`.
fn secs(ms: u64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}

/// `3m12s`, for a file's name.
fn clock_name(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}m{:02}s", s / 60, s % 60)
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// An id as a file name's part.
fn safe(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}

/// A recording's start and length, in ms: its length from its `mvhd`, its
/// start the time in its name (macOS's "Screen Recording 2026-12-11 at
/// 8.13.29 AM.mov"), else its last write less its length. macOS writes a
/// recording a while after it's stopped (16 s and 40 s on jake-air's), and
/// its `mvhd`'s own time is its end, so the name's is the nearer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recorded {
    pub start_ms: u64,
    pub length_ms: u64,
}

/// `path`'s start and length, if it's a whole recording (a QuickTime or
/// MP4 file with its movie header) written at least [`SETTLED`] ago.
pub fn recorded(path: &Path) -> Option<Recorded> {
    let meta = std::fs::metadata(path).ok()?;
    let end = meta.modified().ok()?;
    if end.elapsed().unwrap_or_default() < SETTLED {
        return None;
    }
    let length_ms = movie_length(path)?;
    let end_ms = end.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64;
    let written = end_ms.saturating_sub(length_ms);
    // The name's time, when it's one before the write's (by up to 10 min).
    let named = named_start(&name_of(path)).filter(|n| *n <= written && written - n < 10 * 60_000);
    Some(Recorded { start_ms: named.unwrap_or(written), length_ms })
}

/// The local time in a recording's name, in ms since the epoch: a date
/// (`2026-12-11`), then a time (`8.13.29`, `08:13:29`), and `AM` or `PM`
/// when it says, as macOS names one in any language.
fn named_start(name: &str) -> Option<u64> {
    let b = name.as_bytes();
    let num = |at: usize, n: usize| -> Option<i64> {
        let d = b.get(at..at + n)?;
        d.iter().all(u8::is_ascii_digit).then(|| std::str::from_utf8(d).ok()?.parse().ok())?
    };
    let date = (0..b.len()).find(|&i| {
        num(i, 4).is_some() && b.get(i + 4) == Some(&b'-') && num(i + 5, 2).is_some() && b.get(i + 7) == Some(&b'-')
    })?;
    let (y, mo, d) = (num(date, 4)?, num(date + 5, 2)?, num(date + 8, 2)?);
    let mut at = date + 10;
    while at < b.len() && !b[at].is_ascii_digit() {
        at += 1;
    }
    let hl = if b.get(at + 1).is_some_and(u8::is_ascii_digit) { 2 } else { 1 };
    let h = num(at, hl)?;
    at += hl;
    let sep = |c: Option<&u8>| matches!(c, Some(b'.' | b':'));
    if !sep(b.get(at)) || !sep(b.get(at + 3)) {
        return None;
    }
    let (mi, sec) = (num(at + 1, 2)?, num(at + 4, 2)?);
    let rest = name[at + 6..].trim_start().to_ascii_lowercase();
    let h = match (rest.starts_with("am"), rest.starts_with("pm")) {
        (true, _) if h == 12 => 0,
        (_, true) if h < 12 => h + 12,
        _ => h,
    };
    let t = jiff::civil::date(y as i16, mo as i8, d as i8).at(h as i8, mi as i8, sec as i8, 0);
    let z = t.to_zoned(jiff::tz::TimeZone::system()).ok()?;
    u64::try_from(z.timestamp().as_millisecond()).ok()
}

/// A QuickTime or MP4 file's length, in ms, from its movie header (`moov`'s
/// `mvhd`). None for a file without one: not a movie, or not whole yet.
pub fn movie_length(path: &Path) -> Option<u64> {
    use std::io::{Read, Seek, SeekFrom};
    // Boxes from `at` to `end`: the one named `want`'s body's start and end.
    fn find(f: &mut std::fs::File, mut at: u64, end: u64, want: &[u8; 4]) -> Option<(u64, u64)> {
        while at + 8 <= end {
            f.seek(SeekFrom::Start(at)).ok()?;
            let mut h = [0u8; 8];
            f.read_exact(&mut h).ok()?;
            let mut len = u32::from_be_bytes(h[..4].try_into().ok()?) as u64;
            let mut head = 8;
            if len == 1 {
                let mut big = [0u8; 8];
                f.read_exact(&mut big).ok()?;
                len = u64::from_be_bytes(big);
                head = 16;
            } else if len == 0 {
                len = end - at;
            }
            if len < head || at + len > end {
                return None;
            }
            if &h[4..] == want {
                return Some((at + head, at + len));
            }
            at += len;
        }
        None
    }
    let mut f = std::fs::File::open(path).ok()?;
    let size = f.metadata().ok()?.len();
    let (moov, moov_end) = find(&mut f, 0, size, b"moov")?;
    let (mvhd, _) = find(&mut f, moov, moov_end, b"mvhd")?;
    f.seek(SeekFrom::Start(mvhd)).ok()?;
    let mut v = [0u8; 1];
    f.read_exact(&mut v).ok()?;
    // Version 1's times are 8 bytes, version 0's 4.
    let (skip, wide) = if v[0] == 1 { (3 + 16, true) } else { (3 + 8, false) };
    f.seek(SeekFrom::Current(skip)).ok()?;
    let mut scale = [0u8; 4];
    f.read_exact(&mut scale).ok()?;
    let scale = u32::from_be_bytes(scale) as u64;
    let duration = if wide {
        let mut d = [0u8; 8];
        f.read_exact(&mut d).ok()?;
        u64::from_be_bytes(d)
    } else {
        let mut d = [0u8; 4];
        f.read_exact(&mut d).ok()?;
        u32::from_be_bytes(d) as u64
    };
    (scale > 0 && duration > 0).then(|| duration.saturating_mul(1000) / scale)
}

/// Where a recording may be, in the order they're looked in: Arugula's
/// folder, macOS's screenshot folder (⌘⇧5's "Save to", the Desktop
/// unless set), and Movies (or Videos).
fn places() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return vec![] };
    let mut out: Vec<PathBuf> = folder().into_iter().collect();
    if cfg!(target_os = "macos") {
        out.push(screenshot_folder(&home));
        out.push(home.join("Movies"));
    } else {
        out.push(home.join("Videos"));
    }
    out.dedup();
    out
}

/// macOS's screenshot folder: `com.apple.screencapture`'s `location`, else
/// the Desktop.
fn screenshot_folder(home: &Path) -> PathBuf {
    let set = std::process::Command::new("defaults")
        .args(["read", "com.apple.screencapture", "location"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty());
    match set {
        Some(s) if s.starts_with("~/") => home.join(&s[2..]),
        Some(s) => PathBuf::from(s),
        None => home.join("Desktop"),
    }
}

/// Why no recording was found, for the card: the Desktop's being unreadable
/// here, when it is.
fn missing() -> String {
    let unreadable = places()
        .into_iter()
        .find(|p| std::fs::read_dir(p).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied));
    let save = if cfg!(target_os = "macos") {
        "Next time, save the recording to Movies/Arugula (⌘⇧5, then Options, then Save to)."
    } else {
        "Next time, save the recording to Videos/Arugula."
    };
    match unreadable {
        Some(p) => format!("No recording of this guided session turned up: {} can't be read here. {save}", p.display()),
        None => {
            format!("No recording of this guided session turned up in Movies/Arugula or the screenshot folder. {save}")
        }
    }
}

/// The recording in `places` that covers most of `from_ms`..`to_ms` (ms
/// since the epoch), of those written since it began.
fn pick(places: &[PathBuf], from_ms: u64, to_ms: u64) -> Option<(PathBuf, Recorded)> {
    let since = UNIX_EPOCH + Duration::from_millis(from_ms);
    let mut best: Option<(u64, PathBuf, Recorded)> = None;
    for dir in places {
        let Ok(read) = std::fs::read_dir(dir) else { continue };
        for e in read.flatten() {
            let p = e.path();
            let movie = p
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| matches!(x.to_ascii_lowercase().as_str(), "mov" | "mp4" | "m4v"));
            let fresh = e.metadata().and_then(|m| m.modified()).is_ok_and(|m| m >= since);
            if !movie || !fresh {
                continue;
            }
            let Some(r) = recorded(&p) else { continue };
            let overlap = (r.start_ms + r.length_ms).min(to_ms).saturating_sub(r.start_ms.max(from_ms));
            if overlap > 0 && best.as_ref().is_none_or(|(o, ..)| overlap > *o) {
                best = Some((overlap, p, r));
            }
        }
    }
    best.map(|(_, p, r)| (p, r))
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch directory of the test's own.
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("arugula-guided-clips-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A test video `secs` long, made by ffmpeg's own source: none when
    /// ffmpeg isn't here (no video is kept in the repo).
    fn video(dir: &Path, name: &str, secs: u32) -> Option<PathBuf> {
        let ff = find("ffmpeg")?;
        let out = dir.join(name);
        let ok = std::process::Command::new(ff)
            .args(["-nostdin", "-loglevel", "error", "-y", "-f", "lavfi", "-i"])
            .arg(format!("testsrc2=size=1920x1080:rate=15:duration={secs}"))
            .args(["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"])
            .arg(&out)
            .status()
            .is_ok_and(|s| s.success());
        ok.then_some(out)
    }

    /// Back-date a file's last write, as if it finished `ago` back.
    fn written(p: &Path, ago: Duration) {
        let f = std::fs::File::options().write(true).open(p).unwrap();
        f.set_modified(SystemTime::now() - ago).unwrap();
    }

    #[test]
    fn a_movies_length_is_its_header() {
        let d = scratch("length");
        let Some(v) = video(&d, "a.mov", 4) else { return eprintln!("no ffmpeg here: skipped") };
        assert_eq!(movie_length(&v), Some(4000));
        let mp4 = video(&d, "b.mp4", 3).unwrap();
        assert_eq!(movie_length(&mp4), Some(3000));
        // Not a movie, or one cut short.
        std::fs::write(d.join("c.mov"), b"not a movie").unwrap();
        assert_eq!(movie_length(&d.join("c.mov")), None);
        let bytes = std::fs::read(&v).unwrap();
        std::fs::write(d.join("d.mov"), &bytes[..bytes.len() / 2]).unwrap();
        // ffmpeg writes `moov` last: half a file has none.
        assert_eq!(movie_length(&d.join("d.mov")), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The recording covering the session is picked over an older one and
    /// one being written, and its start is its end less its length.
    #[test]
    fn the_recording_that_covers_the_session_is_picked() {
        let d = scratch("pick");
        let Some(this) = video(&d, "Screen Recording 1.mov", 6) else { return eprintln!("no ffmpeg here: skipped") };
        let older = video(&d, "Screen Recording 0.mov", 6).unwrap();
        let busy = video(&d, "Screen Recording 2.mov", 6).unwrap();
        std::fs::write(d.join("notes.txt"), b"x").unwrap();
        written(&this, Duration::from_secs(60));
        written(&older, Duration::from_secs(3600));
        let now = now_ms();
        let session = (now - 120_000, now - 30_000);
        let (p, r) = pick(std::slice::from_ref(&d), session.0, session.1).unwrap();
        assert_eq!(p, this);
        assert_eq!(r.length_ms, 6000);
        assert!((now - 66_000).abs_diff(r.start_ms) < 2_000, "{r:?}");
        // The busy one is too fresh; none covers a session an hour on.
        assert!(recorded(&busy).is_none());
        assert!(pick(std::slice::from_ref(&d), now + 3_600_000, now + 3_700_000).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A clip and a still come out of a recording, at most 1280 wide.
    #[tokio::test]
    async fn a_clip_and_a_still_are_cut() {
        let d = scratch("cut");
        let Some(v) = video(&d, "rec.mov", 8) else { return eprintln!("no ffmpeg here: skipped") };
        let cutter = Cutter::Ffmpeg(find("ffmpeg").unwrap());
        let clip = cut_clip(&cutter, &v, &d, "gds_1 0m05s", 2_000, 7_000).await.unwrap();
        let len = movie_length(&clip).unwrap();
        assert!((4_800..=5_300).contains(&len), "about 5 s: {len}");
        let still = cut_still(&cutter, &v, &d, "gds_1 0m05s", 5_000).await.unwrap();
        let jpg = std::fs::read(&still).unwrap();
        assert_eq!(&jpg[..3], &[0xFF, 0xD8, 0xFF]);
        assert!(cut_clip(&cutter, &d.join("none.mov"), &d, "x", 0, 1000).await.is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// macOS's names, in English and another language, and a name with no
    /// time.
    #[test]
    fn a_recordings_name_says_when_it_started() {
        let local = |h: i8, m: i8, s: i8| {
            let t = jiff::civil::date(2026, 12, 11).at(h, m, s, 0);
            t.to_zoned(jiff::tz::TimeZone::system()).unwrap().timestamp().as_millisecond() as u64
        };
        assert_eq!(named_start("Screen Recording 2026-12-11 at 8.13.29 AM.mov"), Some(local(8, 13, 29)));
        assert_eq!(named_start("Screen Recording 2026-12-11 at 12.05.00 AM.mov"), Some(local(0, 5, 0)));
        assert_eq!(named_start("Screen Recording 2026-12-11 at 1.02.03 PM.mov"), Some(local(13, 2, 3)));
        assert_eq!(named_start("Bildschirmaufnahme 2026-12-11 um 17.40.09.mov"), Some(local(17, 40, 9)));
        // The desktop app's own recording (Arugula #2261, crates/desktop/src/screen.rs).
        assert_eq!(named_start("Arugula 2026-12-11 at 14.03.09.mov"), Some(local(14, 3, 9)));
        assert_eq!(named_start("rec.mov"), None);
        assert_eq!(named_start("2026-12-11 notes.mov"), None);
    }

    #[test]
    fn a_parts_query() {
        let q = GuidedClipQuery {
            seq: 4,
            part: "video".into(),
            from_ms: 70_000,
            to_ms: 100_000,
            at_ms: 90_000,
            recording_at: Some(5),
            still: Some("cf_ab/../x".into()),
        };
        assert_eq!(query(&q), "seq=4&part=video&from_ms=70000&to_ms=100000&at_ms=90000&recording_at=5&still=cf_abx");
        assert_eq!((secs(90_500), clock_name(192_000)), ("90.500".to_owned(), "3m12s".to_owned()));
    }
}
