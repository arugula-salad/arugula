//! Recording this Mac's screen for a guided session (Arugula #2261).
//!
//! The daemon can't: macOS gives Screen Recording only to an app the
//! person allows, and arugulad is a launchd binary with no bundle, so
//! `screencapture` from it fails with "could not create image from
//! display" and no prompt. The app is that app: `screencapture`, run as its
//! child, is recorded under Arugula's permission, and
//! `CGRequestScreenCaptureAccess` shows macOS's prompt for it.
//!
//! - **Start** (`screen_start`): `screencapture -v` into Movies/Arugula, the
//!   folder the daemon's `guided_clips` looks in, named with the moment it
//!   started ([`file_name`]). That name is the first thing `guided_clips`
//!   reads a recording's start from, so the clips line up to the second.
//!   Then the page marks it on the guided session as #2244's ⌘⇧5 recording
//!   is (web/src/shared/chat/guided-screen.ts).
//! - **Stop** (`screen_stop`): when the page sees the session end or the
//!   call hung up; when the page that started it goes (its window closed,
//!   or another page loaded in it: [`page_gone`]); when the app quits; and
//!   after [`MAX`] at most. A key on its input stops `screencapture -v`, and
//!   it writes the file.
//! - One recording at a time, for one guided session. A second start for
//!   the same session (two windows on the same call) joins the first
//!   instead of starting another.
//! - **Who may ask:** only the top-level page of a window on control's
//!   origin or the platform page's, not under `/embed` (control's Doc
//!   embed, for the native apps), and only from that page's own origin
//!   ([`may_ask`]). Tauri lets only those origins call these
//!   (`allow_control` in main.rs) and puts its IPC in a window's top frame
//!   only. A block's or an embed's frame is on another origin, and a Doc
//!   prototype's is sandboxed to an opaque one (`null`), so their `Origin`
//!   is refused here even if they reach the IPC.

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use tauri::ipc::Request;

/// macOS's own screen recorder.
const PROGRAM: &str = "/usr/sbin/screencapture";
/// The longest a recording runs: `screencapture -V`.
const MAX: Duration = Duration::from_secs(3 * 60 * 60);
/// A recorder that quits this soon after starting didn't start.
const STARTING: Duration = Duration::from_secs(2);
/// How long a recorder may take to write its file once asked to stop,
/// before it's interrupted, and again before it's killed.
const STOPPING: Duration = Duration::from_secs(20);

/// System Settings → Privacy & Security → Screen & System Audio Recording.
#[cfg(target_os = "macos")]
const SETTINGS: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

/// The commands, for control's page and the platform page (`allow_control`
/// in main.rs).
pub const PERMISSIONS: [&str; 4] =
    ["allow-screen-access", "allow-screen-start", "allow-screen-stop", "allow-screen-settings"];

/// The recording running now.
struct Recording {
    session: String,
    /// When it started, in ms since the epoch.
    at: u64,
    /// The windows whose pages started it (or joined it): it stops when the
    /// last of their pages goes.
    windows: Vec<String>,
    child: Child,
    path: PathBuf,
}

static NOW: Mutex<Option<Recording>> = Mutex::new(None);

/// What `screen_access` answers.
#[derive(Debug, Serialize)]
pub struct Access {
    /// `granted`, `denied` (never allowed, or turned off in System
    /// Settings: macOS doesn't tell them apart), or `unsupported` off
    /// macOS.
    pub access: &'static str,
    /// This machine's id in control, when it's joined to the control the
    /// page is on: the page offers **Record this Mac's screen** for it.
    pub machine: Option<String>,
}

/// What `screen_start` answers: when it started, in ms since the epoch, and
/// its file.
#[derive(Debug, Serialize)]
pub struct Started {
    pub at: u64,
    pub path: String,
    /// It was recording this session already (another window started it):
    /// this page mustn't discard it.
    pub already: bool,
}

/// Whether the app may record the screen, and this machine's id in
/// control ([`Access`]).
#[tauri::command]
pub fn screen_access(window: tauri::WebviewWindow, request: Request<'_>) -> Result<Access, String> {
    asked_by_page(&window, &request)?;
    let local = crate::cloud::cached();
    let joined = local.control.is_some() && local.control == crate::cloud::control();
    Ok(Access { access: access(), machine: local.id.filter(|_| joined) })
}

/// Record the screen for guided session `session`, into Movies/Arugula.
/// Refused with `denied` when macOS hasn't let the app record (it asks,
/// the first time), and with the recorder's words when it quits at once.
#[tauri::command]
pub async fn screen_start(
    window: tauri::WebviewWindow,
    request: Request<'_>,
    session: String,
) -> Result<Started, String> {
    asked_by_page(&window, &request)?;
    if access() == "unsupported" {
        return Err("only the app on a Mac records the screen".into());
    }
    if access() != "granted" && !on_main(&window, ask)? {
        return Err("denied".into());
    }
    let dir = folder().ok_or("no home folder")?;
    tauri::async_runtime::spawn_blocking(move || start(Path::new(PROGRAM), &dir, &session, window.label()))
        .await
        .map_err(|e| e.to_string())?
}

/// Stop guided session `session`'s recording, if it's the one running, and
/// wait for its file. `discard`: remove the file too (it was never marked).
/// Answers whether one stopped.
#[tauri::command]
pub async fn screen_stop(
    window: tauri::WebviewWindow,
    request: Request<'_>,
    session: String,
    discard: Option<bool>,
) -> Result<bool, String> {
    asked_by_page(&window, &request)?;
    tauri::async_runtime::spawn_blocking(move || stop(Some(&session), discard.unwrap_or(false)))
        .await
        .map_err(|e| e.to_string())
}

/// Open the Screen Recording pane of System Settings. macOS only.
#[tauri::command]
pub fn screen_settings(window: tauri::WebviewWindow, request: Request<'_>) -> Result<(), String> {
    asked_by_page(&window, &request)?;
    #[cfg(target_os = "macos")]
    {
        crate::open_with_system(&SETTINGS.parse().map_err(|e| format!("{e}"))?);
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    Err("only on macOS".into())
}

/// `f`'s answer, run on the app's main thread: macOS's prompt is UI.
fn on_main<T: Send + 'static>(window: &tauri::WebviewWindow, f: fn() -> T) -> Result<T, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    window.run_on_main_thread(move || drop(tx.send(f()))).map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())
}

/// The page and the frame that ask are both control's or the platform
/// page's (Tauri lets only those call these, and this checks again, the
/// window too).
fn asked_by_page(window: &tauri::WebviewWindow, request: &Request<'_>) -> Result<(), String> {
    let page = window.url().map_err(|e| e.to_string())?;
    let frame = request.headers().get("origin").and_then(|o| o.to_str().ok());
    let origins =
        crate::platform::window_origins(crate::cloud::control().as_deref(), crate::cloud::platform().as_ref());
    if !may_ask(&page, frame, &origins) {
        return Err("only control's page and the platform page record the screen".into());
    }
    Ok(())
}

/// [`asked_by_page`]: `page`, the window's top-level page, is on one of
/// `origins` and not under `/embed`, and `frame`, the asking frame's
/// `Origin`, is that page's own.
fn may_ask(page: &tauri::Url, frame: Option<&str>, origins: &[String]) -> bool {
    let origin = page.origin().ascii_serialization();
    let embed = page.path() == "/embed" || page.path().starts_with("/embed/");
    origins.contains(&origin) && frame == Some(origin.as_str()) && !embed
}

/// Stop whatever is recording: the app is quitting.
pub fn stop_any() {
    stop(None, false);
}

/// Window `label`'s page went (it closed, or another page loaded): it no
/// longer follows the recording, and when no page that started or joined
/// it is left, nothing would stop it when its guided session ends, so it
/// stops. On a thread: stopping waits for the file.
pub fn page_gone(label: &str) {
    let session = {
        let mut now = NOW.lock().unwrap();
        let Some(r) = now.as_mut() else { return };
        let had = r.windows.len();
        r.windows.retain(|w| w != label);
        if r.windows.len() == had || !r.windows.is_empty() {
            return;
        }
        r.session.clone()
    };
    std::thread::spawn(move || stop(Some(&session), false));
}

/// Start `program` recording into `dir`, for `session`, from window
/// `window`'s page, in place of nothing: one recording at a time. The same
/// session's already running: `window` joins it (`already`).
fn start(program: &Path, dir: &Path, session: &str, window: &str) -> Result<Started, String> {
    let mut now = NOW.lock().unwrap();
    if let Some(r) = now.as_mut()
        && r.child.try_wait().ok().flatten().is_none()
    {
        if r.session != session {
            return Err("this Mac is recording another guided session".into());
        }
        if !r.windows.iter().any(|w| w == window) {
            r.windows.push(window.into());
        }
        return Ok(Started { at: r.at, path: r.path.display().to_string(), already: true });
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("making {}: {e}", dir.display()))?;
    let started = SystemTime::now();
    let path = dir.join(file_name(&jiff::Zoned::now()));
    let mut child = Command::new(program)
        // A video (-v) of the main display with clicks shown (-k), no
        // camera sound (-x) and no audio, for at most MAX (-V).
        .args(["-v", "-x", "-k", "-V", &MAX.as_secs().to_string()])
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("starting {}: {e}", program.display()))?;
    // What it says, read to its end on a thread, so a full pipe never
    // holds it up; only needed if it quits at once.
    let said = child.stderr.take().map(|mut e| {
        std::thread::spawn(move || {
            let mut said = String::new();
            let _ = e.read_to_string(&mut said);
            said
        })
    });
    let until = Instant::now() + STARTING;
    while Instant::now() < until {
        if let Ok(Some(status)) = child.try_wait() {
            let said = said.and_then(|t| t.join().ok()).unwrap_or_default();
            let _ = std::fs::remove_file(&path);
            let said = said.trim();
            return Err(if said.is_empty() {
                format!("the screen recording stopped at once ({status})")
            } else {
                said.into()
            });
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let at = started.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or_default();
    let shown = path.display().to_string();
    *now = Some(Recording { session: session.into(), at, windows: vec![window.into()], child, path });
    Ok(Started { at, path: shown, already: false })
}

/// Stop the recording, if it's `session`'s (or any, for `None`). Answers
/// whether one was running.
fn stop(session: Option<&str>, discard: bool) -> bool {
    let r = {
        let mut now = NOW.lock().unwrap();
        if now.as_ref().is_none_or(|r| session.is_some_and(|s| s != r.session)) {
            return false;
        }
        now.take()
    };
    let Some(Recording { mut child, path, .. }) = r else { return false };
    // `screencapture -v` stops on a key; then an interrupt; then a kill.
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(b"\n");
    }
    if !exited(&mut child, STOPPING) {
        #[cfg(unix)]
        let _ = Command::new("kill").args(["-INT", &child.id().to_string()]).status();
        if !exited(&mut child, STOPPING) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    if discard {
        let _ = std::fs::remove_file(&path);
    }
    true
}

fn exited(child: &mut Child, within: Duration) -> bool {
    let until = Instant::now() + within;
    loop {
        if child.try_wait().ok().flatten().is_some() {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// `Arugula 2026-12-12 at 14.03.09.mov`: the local date and time it
/// started, in the shape the daemon's `guided_clips` reads a recording's
/// start from (`named_start`), as macOS's own "Screen Recording … at …".
fn file_name(at: &jiff::Zoned) -> String {
    format!("Arugula {}.mov", at.strftime("%Y-%m-%d at %H.%M.%S"))
}

/// Movies/Arugula: where the daemon's `guided_clips` looks first.
fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Movies").join("Arugula"))
}

#[cfg(target_os = "macos")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

#[cfg(target_os = "macos")]
fn access() -> &'static str {
    // SAFETY: no arguments; it only asks TCC.
    if unsafe { CGPreflightScreenCaptureAccess() } { "granted" } else { "denied" }
}

#[cfg(not(target_os = "macos"))]
fn access() -> &'static str {
    "unsupported"
}

/// macOS's prompt, the first time: it answers before the person does, so
/// a first start is refused and the next, once they've allowed it, records.
#[cfg(target_os = "macos")]
fn ask() -> bool {
    // SAFETY: no arguments; it asks TCC, and shows the prompt once.
    unsafe { CGRequestScreenCaptureAccess() }
}

#[cfg(not(target_os = "macos"))]
fn ask() -> bool {
    false
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A stand-in for `screencapture -v`: writes its file once a line comes
    /// in, as the real one writes it once stopped. `quits`: it fails at once,
    /// as `screencapture` does without the permission.
    fn recorder(dir: &Path, quits: bool) -> PathBuf {
        let p = dir.join("screencapture");
        let body = if quits {
            "echo 'could not create image from display' >&2; exit 1".to_string()
        } else {
            r#"for a; do out="$a"; done; read -r _; printf 'moov' > "$out""#.to_string()
        };
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("arugula-screen-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    // One test for the one recording at a time: they share `NOW`.
    #[test]
    fn a_recording_starts_stops_and_says_why_it_failed() {
        let d = scratch("rec");
        let movies = d.join("Movies").join("Arugula");

        let failing = recorder(&d, true);
        let e = start(&failing, &movies, "gds_a", "w0").unwrap_err();
        assert_eq!(e, "could not create image from display");
        assert!(!stop(Some("gds_a"), false), "nothing was left running");

        let program = recorder(&d, false);
        let got = start(&program, &movies, "gds_a", "w0").unwrap();
        assert!(got.path.ends_with(".mov") && got.path.contains("/Movies/Arugula/Arugula "), "{}", got.path);
        assert!(!got.already);
        // Two windows on the same call: the second joins it.
        let joined = start(&program, &movies, "gds_a", "w9").unwrap();
        assert!(joined.already && joined.path == got.path && joined.at == got.at);
        assert!(start(&program, &movies, "gds_b", "w0").unwrap_err().contains("another guided session"));
        assert!(!stop(Some("gds_b"), false), "another session's stop leaves it");
        assert!(stop(Some("gds_a"), false));
        assert_eq!(std::fs::read(&got.path).unwrap(), b"moov", "stopped, it wrote its file");

        let again = start(&program, &movies, "gds_c", "w0").unwrap();
        stop_any();
        assert!(Path::new(&again.path).exists());
        let _ = std::fs::remove_file(&again.path);

        // Never marked: its file goes.
        std::thread::sleep(Duration::from_secs(1));
        let discarded = start(&program, &movies, "gds_d", "w0").unwrap();
        assert!(stop(Some("gds_d"), true));
        assert!(!Path::new(&discarded.path).exists());

        // Its pages went: a window that isn't its own leaves it, and so does
        // one of the two that started and joined it; the last stops it.
        std::thread::sleep(Duration::from_secs(1));
        let paged = start(&program, &movies, "gds_e", "w1").unwrap();
        assert!(start(&program, &movies, "gds_e", "w2").unwrap().already);
        page_gone("w0");
        page_gone("w2");
        std::thread::sleep(Duration::from_millis(300));
        assert!(NOW.lock().unwrap().is_some());
        page_gone("w1");
        let until = Instant::now() + Duration::from_secs(5);
        while NOW.lock().unwrap().is_some() || !Path::new(&paged.path).exists() {
            assert!(Instant::now() < until, "its page went, so it stopped");
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_the_top_page_of_control_or_the_platform_asks() {
        let origins = ["https://control.test".to_string(), "https://app.test".to_string()];
        let url = |u: &str| u.parse::<tauri::Url>().unwrap();
        let asks = |page: &str, frame: Option<&str>| may_ask(&url(page), frame, &origins);
        assert!(asks("https://control.test/", Some("https://control.test")));
        assert!(asks("https://app.test/p/prj_1/chat/r1", Some("https://app.test")));
        // Frames in it: a block's site, an oEmbed's, a Doc prototype's
        // (sandboxed to an opaque origin), or none said.
        assert!(!asks("https://app.test/", Some("https://b-1.blocks.test")), "a block's frame");
        assert!(!asks("https://app.test/", Some("https://www.youtube.com")), "an embed's frame");
        assert!(!asks("https://app.test/", Some("null")), "a Doc prototype's frame");
        assert!(!asks("https://app.test/", None));
        // Control's Doc embed for the native apps, even as the window's page.
        assert!(!asks("https://control.test/embed/p/prj_1/docs/d1", Some("https://control.test")));
        assert!(!asks("https://control.test/embed", Some("https://control.test")));
        assert!(asks("https://control.test/embedded", Some("https://control.test")), "only /embed itself");
        // Not control's or the platform's: the daemon's page, a block's site.
        assert!(!asks("http://127.0.0.1:7681/", Some("http://127.0.0.1:7681")));
        assert!(!asks("https://b-1.blocks.test/", Some("https://b-1.blocks.test")));
        assert!(!may_ask(&url("https://control.test/"), Some("https://control.test"), &[]), "not joined");
    }

    #[test]
    fn its_name_says_when_it_started() {
        let at: jiff::Zoned = "2026-12-12T14:03:09[America/Chicago]".parse().unwrap();
        assert_eq!(file_name(&at), "Arugula 2026-12-12 at 14.03.09.mov");
    }
}
