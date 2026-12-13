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
//! - One recording at a time, for one guided session. Only the pages with
//!   calls on them may ask, control's and the platform page (`allow_control`
//!   in main.rs, checked again here: [`may_ask`]).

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
    /// The window whose page started it.
    window: String,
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
    let page = window.url().map_err(|e| e.to_string())?.origin().ascii_serialization();
    let frame = request.headers().get("origin").and_then(|o| o.to_str().ok());
    let origins =
        crate::platform::window_origins(crate::cloud::control().as_deref(), crate::cloud::platform().as_ref());
    if !may_ask(&page, frame, &origins) {
        return Err("only control's page and the platform page record the screen".into());
    }
    Ok(())
}

/// [`asked_by_page`]: `page`, the window's page's origin, is one of
/// `origins`, and so is `frame`, the asking frame's `Origin`: the same one.
fn may_ask(page: &str, frame: Option<&str>, origins: &[String]) -> bool {
    origins.iter().any(|o| o == page) && frame == Some(page)
}

/// Stop whatever is recording: the app is quitting.
pub fn stop_any() {
    stop(None, false);
}

/// Window `label`'s page went (it closed, or another page loaded): stop
/// the recording it started, since nothing is left to stop it when its
/// guided session ends. On a thread: stopping waits for the file.
pub fn page_gone(label: &str) {
    let session = match NOW.lock().unwrap().as_ref() {
        Some(r) if r.window == label => r.session.clone(),
        _ => return,
    };
    std::thread::spawn(move || stop(Some(&session), false));
}

/// Start `program` recording into `dir`, for `session`, from window
/// `window`'s page, in place of nothing: one recording at a time.
fn start(program: &Path, dir: &Path, session: &str, window: &str) -> Result<Started, String> {
    let mut now = NOW.lock().unwrap();
    if let Some(r) = now.as_mut()
        && r.child.try_wait().ok().flatten().is_none()
    {
        return Err(if r.session == session {
            "this Mac is recording this session already".into()
        } else {
            "this Mac is recording another guided session".into()
        });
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
    *now = Some(Recording { session: session.into(), window: window.into(), child, path });
    Ok(Started { at, path: shown })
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

        // Its page went: another window's going leaves it, its own stops it.
        std::thread::sleep(Duration::from_secs(1));
        let paged = start(&program, &movies, "gds_e", "w1").unwrap();
        page_gone("w0");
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
    fn only_control_and_the_platform_page_ask() {
        let origins = ["https://control.test".to_string(), "https://app.test".to_string()];
        assert!(may_ask("https://control.test", Some("https://control.test"), &origins));
        assert!(may_ask("https://app.test", Some("https://app.test"), &origins));
        assert!(!may_ask("https://app.test", Some("https://block.test"), &origins), "a frame in it");
        assert!(!may_ask("https://app.test", None, &origins));
        assert!(!may_ask("http://127.0.0.1:7681", Some("http://127.0.0.1:7681"), &origins), "the daemon's page");
        assert!(!may_ask("https://control.test", Some("https://control.test"), &[]), "not joined");
    }

    #[test]
    fn its_name_says_when_it_started() {
        let at: jiff::Zoned = "2026-12-12T14:03:09[America/Chicago]".parse().unwrap();
        assert_eq!(file_name(&at), "Arugula 2026-12-12 at 14.03.09.mov");
    }
}
