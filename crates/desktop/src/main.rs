//! Arugula's desktop app (M46): the daemon's own web client in a native
//! window, for macOS, Linux and Windows.
//!
//! - **The daemon stays a separate service**, so panes outlive the window.
//!   The app finds the local one (`ARUGULA_URL`, else the address in the
//!   state directory's `listen` file, else `127.0.0.1:7681`) and loads its
//!   page: the UI and the daemon always match. Loopback callers show the
//!   daemon's local token (`local-token` in the state directory): the
//!   window opens the page through its sign-in link, and the app's own
//!   calls send it as a bearer.
//! - **It installs the daemon when there is none.** The bundle carries
//!   `arugulad` and `arugula` (sidecars, built by `sidecars.sh`). With no
//!   daemon answering, the window opens on a setup page that runs
//!   `arugulad install`: the installed one if there is one (it restarts the
//!   service), else the bundled one, which copies itself to `~/.local/bin`
//!   and registers the launchd agent or systemd unit. The bundled CLI goes
//!   to `~/.local/bin` too, unless an `arugula` is already installed. On a
//!   first install the page says what it puts on the machine and why, and
//!   stays up until Next (Arugula #2398).
//! - **It never replaces a running daemon** (#392): the daemon updates
//!   itself (its web notice's *Update now*, `arugulad update`), so the
//!   app and the daemon release apart. The bundled `arugulad` is only for
//!   a machine with none (first run, offline), and may be older than the
//!   one running. On macOS the app's launch agent runs the bundle's copy,
//!   which hands on to a newer one the daemon's update put in
//!   `~/.local/bin`. A running daemon older than the bundled one is offered
//!   its update on the setup
//!   page, never updated unasked (#661, `compat.rs`).
//! - **Every key reaches the page** (S25), except a Mac's own: on macOS
//!   the app menu has Hide (Cmd-H), Hide Others and Quit (Cmd-Q, #320) and
//!   Close Window (Cmd-Shift-W, #323), and the rest is Edit only (undo,
//!   redo, cut, copy, paste, select all: #2044), so Cmd-W,
//!   T, N, M and U are the client's; on Linux GTK's F10 menu-bar key is
//!   turned off.
//! - **Native notifications** (S25: a webview has no push): a thread
//!   follows the daemon's state, notifies when a pane starts needing you and
//!   no window has focus, and a click opens that pane. The needs-you count
//!   goes on the dock badge (macOS) and the tray, and on the badge with it
//!   chat's unread, which the page counts and sends (`chat_badge`, #498):
//!   a number for mentions and DMs, a dot for unread alone. And what control would
//!   push this device, while the app runs, once control's page turns
//!   *Notify this device* on (`notices.rs`).
//! - **The microphone for calls** (Arugula #2045): the client's pages and
//!   the platform page have it (`may_capture`); when macOS has it off for
//!   the app, the call bar says so and opens its pane in System Settings
//!   (`mic.rs`).
//! - **A guided session's screen recording** (Arugula #2261): a call's
//!   page (control's, the platform page) asks the app to record this Mac's screen, which the daemon can't
//!   (no bundle, so no Screen Recording permission), and to stop when the
//!   session ends (`screen.rs`).
//! - **Every machine, through Arugula cloud** (M48, #159): once this
//!   machine is joined, the window is control's own client, signed in
//!   through the person's browser (`cloud.rs`). A join (or a leave) while
//!   the app is open moves the window there too (#204).
//! - **Its own profile per older WebKitGTK** (Linux): the .deb and the
//!   AppImage share one, and a newer WebKitGTK's storage breaks an older
//!   one (`profile.rs`).
//! - **Tabs in the titlebar** (M46): the client's bar is the titlebar
//!   (macOS: under the window buttons; Linux: undecorated, with the
//!   client's own buttons). On macOS new windows join the first as native
//!   tabs, which *Move Tab to New Window* takes back out. When AppKit shows
//!   its tab bar, the page's bar moves below it (`tab_bars`, #323).
//! - **`arugula://` links** (`links.rs`), **a global hotkey**, off by
//!   default (`settings.rs`), and **app updates** (`updates.rs`).
//! - **The file managers** (M47): Finder's *New Arugula Tab Here*
//!   service (`finder.rs`) and `.command` files on macOS; Nautilus's
//!   *Open in Arugula* (`linux/nautilus/arugula.py`) on Linux.
//! - A tray icon with *New window* and *This machine* (which brings forward
//!   a window already showing this machine, #323); one instance (a second
//!   launch opens a window in the first).
//! - **The daemon in the menus** (#322, `daemon.rs`): a *Daemon* submenu
//!   in the tray, and on macOS in the app menu and the Dock icon's menu
//!   (with *This machine*), says the daemon's version, state and service
//!   and this machine's standing with control (#325), and restarts, stops
//!   and starts it. When control drops this machine, a native
//!   notification, once per drop, whose click opens Getting started's join.
//! - **Windows** (M54, #217; the daemon since M59, #222): the app
//!   carries `arugulad` and sets it up the same way, as a scheduled task
//!   (`arugulad install`). Only the *Daemon* menu and what follows the
//!   daemon for it (`daemon.rs`) aren't there yet.
//!
//! ## What the app uses from the daemon (#390)
//!
//! The app and the daemon will ship apart (#388), so an app can meet an
//! older or a newer daemon. This is everything it relies on. A daemon that
//! changes any of it so that an app built before would break bumps
//! `arugula_proto::PROTOCOL`; the app checks that number at launch
//! (`compat.rs`).
//!
//! - **`proto` types**: [`ServerMsg`]'s `hello`, `state` and `delta`
//!   (others are skipped), [`State`] and [`State::apply`], and of each pane
//!   its `id`, [`Attention`] (`needs_input`), `reason.headline` and
//!   `command`, for notifications and the badge.
//! - **`GET /ws`**: the WebSocket, with the local token as a bearer. The
//!   app only reads it.
//! - **`GET /api/host`**: `version` and `protocol`
//!   (`compat.rs`; absent means the baseline, and below 0.19.0 too old,
//!   #317), `name` and `control` (`cloud.rs`), `control_state`
//!   (`daemon.rs`; absent from older daemons, which then never notify of
//!   a drop).
//! - **`GET /api/update`** (`apply`, `command`; `newer` and `latest` for
//!   the *Daemon* menu) and **`POST /api/update/apply`** (#391): the
//!   daemon's own update, which the setup page offers when the daemon is
//!   too old for this app (`compat.rs`), and the *Daemon* menu when a newer
//!   one is out (`daemon.rs`).
//! - **`GET /api/setup?part=agents`** (`adapters`: `kind`, `label`,
//!   `state`, `outdated`, `found`, `pinned`): an agent here without its
//!   adapter, for one notification (`daemon.rs`, #335).
//! - **`POST /api/run`** `{cwd, command}`, answering `{pane}`: a new tab
//!   for `arugula://open`, a folder or a `.command` file (`links.rs`).
//! - **The page**: `/`, `/#pane=N` and `/#getting-started=SECTION`, the
//!   sign-in link `/auth?token=…&next=…`, and the `arugula:open-pane` and
//!   `arugula:getting-started` events the app sends a page already open. The other way, the page reads
//!   `window.__arugulaApp` and uses the app's window permissions
//!   (capabilities/default.json).
//! - **The local files**: the state directory's `listen` (the address),
//!   `local-token` and `first-run-v2` (First run v2's switch, which the app
//!   reads itself and tells its pages, Arugula #2448), and `control.json`'s `cert.device` (this machine on
//!   control, so a relayed copy of its own pane's notification isn't shown
//!   twice, `notices.rs`).
//! - **The service install**: `arugulad install`, which copies itself to
//!   `~/.local/bin` (Windows: `%LOCALAPPDATA%\Programs\arugula`), keeps the
//!   flags the last install wrote and (re)starts the service: the systemd
//!   user unit `arugulad.service`, the launchd agent `arugulad`, or the
//!   scheduled task `arugulad`. On macOS the app's own launch agent runs
//!   the bundled copy instead (`service.rs`). And `arugulad --version`,
//!   printing `arugulad X.Y.Z`.

mod cloud;
mod compat;
mod daemon;
#[cfg(target_os = "macos")]
mod finder;
mod frames;
mod links;
mod mic;
mod newest;
mod notices;
#[cfg(target_os = "macos")]
mod notify_mac;
mod offline;
mod own_daemon;
mod panics;
mod platform;
mod profile;
mod screen;
#[cfg(target_os = "macos")]
mod service;
mod settings;
mod signin_window;
mod updates;

use std::{
    collections::HashMap,
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use arugula_proto::{Attention, ServerMsg, State};
use tauri::{
    AppHandle, Manager, WebviewUrl, WebviewWindowBuilder,
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::TrayIconBuilder,
};

static WINDOWS: AtomicUsize = AtomicUsize::new(0);
/// Why the daemon couldn't be reached, for the page that says so.
static STATUS: Mutex<String> = Mutex::new(String::new());
static ADDR: OnceLock<String> = OnceLock::new();
/// Held while the app starts, installs or re-registers the daemon.
static ONE: Mutex<()> = Mutex::new(());

/// The daemon's state directories, the one to read first first: its own
/// name's, then the old name's: a daemon set up before the rename keeps
/// its state where it was.
fn state_dirs() -> Vec<PathBuf> {
    if let Some(d) = std::env::var_os("ARUGULA_STATE_DIR") {
        return vec![PathBuf::from(d)];
    }
    // Windows: the daemon's (`%LOCALAPPDATA%\arugula\state`, M56).
    #[cfg(windows)]
    let (base, under) = (std::env::var_os("LOCALAPPDATA").map(PathBuf::from), |d: PathBuf| d.join("state"));
    #[cfg(not(windows))]
    let (base, under) = (
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state"))),
        |d: PathBuf| d,
    );
    let Some(base) = base else { return Vec::new() };
    ["arugula", arugula_proto::rename::OLD].iter().map(|n| under(base.join(n))).collect()
}

/// `name` in the daemon's state directory: the first that has it.
fn state_file(name: &str) -> Option<PathBuf> {
    state_dirs().into_iter().map(|d| d.join(name)).find(|f| f.is_file())
}

/// `host:port` of the local daemon.
fn addr() -> &'static str {
    ADDR.get_or_init(|| {
        if let Ok(u) = std::env::var("ARUGULA_URL") {
            return u.trim_start_matches("http://").trim_end_matches('/').to_string();
        }
        state_file("listen")
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "127.0.0.1:7681".into())
    })
}

fn page() -> String {
    format!("http://{}", addr())
}

/// The local daemon's token, which loopback callers show.
fn local_token() -> Option<String> {
    let file = std::env::var_os("ARUGULA_LOCAL_TOKEN_FILE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| state_file("local-token"))?;
    std::fs::read_to_string(file).ok().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// `Authorization` for the app's own calls to the daemon.
fn bearer() -> Option<String> {
    local_token().map(|t| format!("Bearer {t}"))
}

/// `path` on the daemon's page, through its sign-in link (whose page gives
/// the window's storage the daemon's page key and goes on to `path`).
fn page_at(path: &str) -> tauri::Url {
    let url = match local_token() {
        Some(t) => {
            let next: String = path
                .bytes()
                .map(|b| match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                        (b as char).to_string()
                    }
                    _ => format!("%{b:02X}"),
                })
                .collect();
            format!("{}/auth?token={t}&next={next}", page())
        }
        None => format!("{}{path}", page()),
    };
    url.parse().unwrap()
}

fn reachable() -> bool {
    let Some(sa) = addr().to_socket_addrs().ok().and_then(|mut a| a.next()) else { return false };
    TcpStream::connect_timeout(&sa, Duration::from_millis(400)).is_ok()
}

/// An installed copy of the first of `names` there is: `~/.local/bin`,
/// Homebrew, then `PATH`; on Windows, where `arugulad install` puts it,
/// then `PATH`.
fn installed(names: &[&str]) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut dirs: Vec<PathBuf> = home.iter().map(|h| h.join(".local/bin")).collect();
    if cfg!(windows) {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        dirs.extend(local.iter().map(|l| l.join("Programs").join("arugula")));
    } else {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
    }
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    names.iter().find_map(|name| {
        let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        let ours = bundled(&name);
        dirs.iter().map(|d| d.join(&name)).find(|p| p.is_file() && Some(p) != ours.as_ref())
    })
}

/// The daemon.
const DAEMON: [&str; 1] = ["arugulad"];

/// The copy of `name` this app carries, next to its own executable.
fn bundled(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let name = name.strip_suffix(std::env::consts::EXE_SUFFIX).unwrap_or(name);
    Some(exe.parent()?.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))).filter(|p| p.is_file())
}

/// macOS: a downloaded app's files carry the quarantine flag, and a copy
/// out of the bundle keeps it, which can stop launchd from running the
/// daemon. The person already allowed the app; clear it on what we copy.
fn unquarantine(path: &std::path::Path) {
    if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("xattr").args(["-d", "com.apple.quarantine"]).arg(path).output();
    }
}

/// The bundled CLI into `~/.local/bin`, when no `arugula` is installed.
/// (Windows: `arugulad install` puts it beside itself, on PATH.) On a Mac,
/// `arugulad` too, as a link, when none is installed (#550): the app's
/// launch agent runs the bundle's, so nothing else puts one on PATH for
/// `arugulad join` or `arugulad update`. (Elsewhere `arugulad install`
/// copies itself there, and a later one replaces the link with a copy.)
///
/// Then `~/.local/bin` on the PATH of new terminals, when it isn't (#883):
/// stock macOS zsh doesn't have it (`arugula_proto::shell_path`). In the
/// background, so it doesn't hold up the daemon.
fn install_cli() -> Option<PathBuf> {
    if cfg!(windows) {
        return None;
    }
    let cli = install_cli_files();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from)
        && ["arugula", "arugulad"].iter().any(|n| home.join(".local/bin").join(n).exists())
    {
        std::thread::spawn(move || {
            use arugula_proto::shell_path;
            let done = shell_path::ensure(&home, &shell_path::login_shell());
            if let Some(note) = done.note(&home) {
                eprintln!("arugula: {note}");
            }
        });
    }
    cli
}

/// `install_cli`'s copies and links.
fn install_cli_files() -> Option<PathBuf> {
    // Only the new names: ones from before the rename stay, beside these.
    if installed(&["arugulad"]).is_none() {
        link_to_bundle("arugulad");
    }
    if installed(&["arugula"]).is_some() {
        return None;
    }
    if let Some(dst) = link_to_bundle("arugula") {
        return Some(dst);
    }
    let src = bundled("arugula")?;
    let dir = PathBuf::from(std::env::var_os("HOME")?).join(".local/bin");
    std::fs::create_dir_all(&dir).ok()?;
    let dst = dir.join("arugula");
    std::fs::copy(&src, &dst).ok()?;
    unquarantine(&dst);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dst, std::fs::Permissions::from_mode(0o755));
    }
    Some(dst)
}

/// macOS, with the app in Applications: `~/.local/bin/NAME` as a link to
/// the bundle's copy, which app updates keep current. Elsewhere (a disk
/// image, Downloads) the app may move, so none.
fn link_to_bundle(name: &str) -> Option<PathBuf> {
    let src = bundled(name)?;
    if !cfg!(target_os = "macos") || !src.components().any(|c| c.as_os_str() == "Applications") {
        return None;
    }
    let dir = PathBuf::from(std::env::var_os("HOME")?).join(".local/bin");
    std::fs::create_dir_all(&dir).ok()?;
    let dst = dir.join(name);
    let _ = std::fs::remove_file(&dst);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&src, &dst).ok()?;
    Some(dst)
}

/// Reach the daemon: start the installed one, or install the bundled one.
/// Never starts a second daemon: `arugulad install` (re)starts the one
/// service.
fn ensure_daemon() -> Result<(), String> {
    // One at a time: a second window's setup page waits for the first's.
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    start_daemon()
}

/// `ensure_daemon`, with `ONE` held.
fn start_daemon() -> Result<(), String> {
    if reachable() {
        return Ok(());
    }
    // A first install: the newest release, not the copy the app carries
    // (#2156). On a Mac, only for the app's launch agent, which hands on to
    // it.
    let first = installed(&DAEMON).is_none() && bundled("arugulad").is_some();
    #[cfg(target_os = "macos")]
    if service::usable() && !service::installed_by_script() && std::env::var_os("ARUGULA_NO_LAUNCH_AGENT").is_none() {
        if first {
            newest::before_first_install();
        }
        match start_agent() {
            Ok(()) => return Ok(()),
            Err(e) => {
                eprintln!("arugula: the app's launch agent: {e}; installing with arugulad install instead");
                let _ = service::unregister();
            }
        }
    }
    if first && !cfg!(target_os = "macos") {
        newest::before_first_install();
    }
    let Some(bin) = installed(&DAEMON).or_else(|| bundled("arugulad")) else {
        return Err(format!(
            "Nothing answers at {}, arugulad isn't installed, and this app doesn't carry one.",
            addr()
        ));
    };
    let out =
        std::process::Command::new(&bin).arg("install").output().map_err(|e| format!("{}: {e}", bin.display()))?;
    // `install` copied itself to ~/.local/bin (and restarted the service).
    if let (Some(home), Some(name)) = (std::env::var_os("HOME"), bin.file_name()) {
        let copied = PathBuf::from(home).join(".local/bin").join(name);
        if copied != bin {
            unquarantine(&copied);
        }
    }
    let cli = install_cli();
    for _ in 0..60 {
        if reachable() {
            if let Some(cli) = cli {
                eprintln!("arugula: installed the CLI at {}", cli.display());
            }
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Err(format!(
        "Ran {} install, but nothing answers at {}.\n{}{}",
        bin.display(),
        addr(),
        String::from_utf8_lossy(&out.stdout).trim(),
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}

/// macOS: the daemon as the app's launch agent (`service.rs`), registered
/// the first time, started again if it isn't answering. An agent that
/// can't start where it was registered (the app moved since: its program
/// is relative to that bundle, #177) is registered again, from here.
#[cfg(target_os = "macos")]
fn start_agent() -> Result<(), String> {
    let cli = install_cli();
    let answers = || {
        for _ in 0..60 {
            if reachable() {
                if let Some(cli) = &cli {
                    eprintln!("arugula: installed the CLI at {}", cli.display());
                }
                return true;
            }
            if service::spawn_failed() {
                return false;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        false
    };
    if service::registered() {
        match service::restart() {
            Ok(()) if answers() => return Ok(()),
            Ok(()) => eprintln!("arugula: the daemon's launch agent didn't start; registering it again from here"),
            Err(e) => eprintln!("arugula: {e}; registering the daemon's launch agent again from here"),
        }
        service::unregister()?;
    }
    service::register()?;
    eprintln!("arugula: registered the daemon's launch agent ({})", service::LABEL);
    if answers() {
        return Ok(());
    }
    Err(format!("the launch agent is {}, but nothing answers at {}", service::status(), addr()))
}

/// Where a new window starts:
/// - no daemon answering: the setup page, which installs or starts it
///   (`retry`) and then comes back here;
/// - a daemon speaking a protocol this app doesn't (#390): the setup page,
///   which says which side is behind and offers its update (`compat.rs`);
/// - joined to control and signed in: control's client, every machine;
///   while control doesn't answer, the daemon's own page (`offline.rs`);
/// - joined, not signed in: the app's sign-in page;
/// - otherwise (or "just this machine"): the daemon's own page.
fn target(app: &AppHandle) -> WebviewUrl {
    if !reachable() || compat::mismatch().is_some() {
        return WebviewUrl::App("index.html".into());
    }
    WebviewUrl::External(home(app))
}

fn home(app: &AppHandle) -> tauri::Url {
    let control = cloud::local().control;
    let to = home_of(control.as_deref(), |c| cloud::local_only(app, c), |c| cloud::signed_in(app, c));
    match to {
        Home::Control(c) if offline::down(&c) => page_at("/"),
        Home::Control(c) => format!("{c}/").parse().unwrap(),
        Home::SignIn => cloud::app_url(cloud::SIGNIN),
        Home::Page => page_at("/"),
    }
}

#[derive(Debug, PartialEq)]
enum Home {
    Control(String),
    SignIn,
    Page,
}

/// `home` without the app: the machine's `control`, whether "Just this
/// machine" was chosen for it, and whether the window is signed in to it.
fn home_of(control: Option<&str>, local_only: impl Fn(&str) -> bool, signed_in: impl Fn(&str) -> bool) -> Home {
    match control {
        Some(c) if !local_only(c) => {
            if signed_in(c) {
                Home::Control(c.to_owned())
            } else {
                Home::SignIn
            }
        }
        _ => Home::Page,
    }
}

/// The daemon's page, control's page and the app's own pages stay in the
/// window. Of `about:`, only an empty frame (a browser or app block before
/// it has an address) and a Doc prototype's `srcdoc` frame. Never a
/// `data:` or `blob:` page: neither is anyone's page of ours.
fn ours(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" => true,
        "about" => matches!(url.path(), "blank" | "srcdoc"),
        "http" | "https" => control_page(url) || daemons(url) || url.host_str() == Some("tauri.localhost"),
        _ => false,
    }
}

/// Whether a page may have the microphone (or, `camera`, the camera): the
/// client's own pages both (a lent device's record_audio, S33; scanning a
/// QR code), and the platform page (`platform`, control's own origin,
/// exactly) the microphone only, for a thread's call (Arugula #2045). The
/// scanner isn't on the platform page.
fn may_capture(url: &tauri::Url, camera: bool, platform: Option<&tauri::Url>) -> bool {
    ours(url) || (!camera && platform::is_platform(url, platform))
}

/// A file one of our pages made to save (a Doc's Markdown, recovery
/// codes): an `<a download>` to a `blob:` of its own origin. WebKitGTK
/// asks `on_navigation` about these before it turns them into a download,
/// so a no would stop the download. Only that navigation takes it, not
/// `ours` (a window, the microphone).
fn own_download(url: &tauri::Url) -> bool {
    url.scheme() == "blob"
        && tauri::Url::parse(url.path())
            .is_ok_and(|made| matches!(made.scheme(), "http" | "https") && (ours(&made) || platform_page(&made)))
}

/// Where the daemon's page is, as origins: its address, and `localhost`
/// on its port, which `daemons` takes as the same page. The `remote`
/// capability for its page names these (`allow_daemon`), not every
/// loopback port.
fn daemon_origins(addr: &str) -> Vec<String> {
    let mut origins = vec![format!("http://{addr}")];
    if let Some((host, port)) = addr.rsplit_once(':')
        && host != "localhost"
    {
        origins.push(format!("http://localhost:{port}"));
    }
    origins
}

/// The platform page (`platform.rs`): on the origin control's
/// `/control.json` says, when it says one.
fn platform_page(url: &tauri::Url) -> bool {
    platform::is_platform(url, cloud::platform().as_ref())
}

/// A block's origin (`frames.rs`): wry asks `on_navigation` about frames
/// too on macOS and Linux, and a port or editor block's frame is on one.
fn block_frame(url: &tauri::Url) -> bool {
    let control = cloud::control().and_then(|c| c.parse::<tauri::Url>().ok());
    frames::is_block(url, control.as_ref(), cloud::block_domain().as_deref())
}

/// Control's own page.
fn control_page(url: &tauri::Url) -> bool {
    cloud::control().and_then(|c| c.parse::<tauri::Url>().ok()).is_some_and(|c| c.origin() == url.origin())
}

/// Picks a kind of page by its URL.
type Page = fn(&tauri::Url) -> bool;

/// The pages that keep one window each (#1596, #1661), and whether a
/// target=_blank link from that page to itself goes to it too: the
/// platform page's does; control's and the daemon's open another window
/// (*Open in a new window*, web/src/shared/desktop.ts).
fn one_window(url: &tauri::Url) -> Option<(Page, bool)> {
    if platform_page(url) {
        Some((platform_page, true))
    } else if control_page(url) {
        Some((control_page, false))
    } else if daemons(url) {
        Some((daemons, false))
    } else {
        None
    }
}

/// The local daemon's own page (or its sign-in link).
fn daemons(url: &tauri::Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.host_str().zip(url.port_or_known_default()).is_some_and(|(h, p)| {
            format!("{h}:{p}") == addr() || (h == "localhost" && addr().ends_with(&format!(":{p}")))
        })
}

/// Follows the daemon's join (#204): when it joins control (from the CLI,
/// or Getting started's button) or leaves, windows showing the old home
/// move to the new one (`cloud::moves`), as a restart would have.
fn follow_join(app: AppHandle) {
    let mut was = cloud::control();
    // Whether `was` is from a reading of this loop's: a launch whose daemon
    // wasn't up yet knew nothing, and its first answer is no join.
    let mut heard = false;
    loop {
        // Control's block domain, before a block's frame needs it, and its
        // platform page, whose window controls need their permissions.
        cloud::learn_control_json();
        allow_control(&app);
        std::thread::sleep(JOIN_POLL);
        if !reachable() {
            continue;
        }
        let now = cloud::local().control;
        let joined = heard && was.is_none() && now.is_some();
        heard = true;
        if now == was {
            continue;
        }
        eprintln!("arugula: this machine's control is now {}", now.as_deref().unwrap_or("none"));
        // First run v2's sign-in window made this join (Arugula #2449):
        // it signs the window in itself, so nothing moves for it.
        if signin_window::busy() {
            eprintln!("arugula: the app's sign-in window joined this machine");
            allow_control(&app);
            was = now;
            continue;
        }
        // Joined while the app watched: the window's sign-in, where it
        // moves, starts by itself (#2161).
        if joined {
            cloud::joined_here();
        }
        // A new control: "just this machine" was said of the old one.
        cloud::set_local_only(&app, None);
        allow_control(&app);
        let home = home(&app);
        // The old control's platform page, still known until the new
        // control's `/control.json` is read.
        let was_platform = was.as_deref().and_then(cloud::platform_of);
        for w in app.webview_windows().into_values() {
            let Ok(url) = w.url() else { continue };
            if cloud::moves(was.as_deref(), was_platform.as_ref(), now.as_deref(), &url, daemons(&url)) {
                let to = home.clone();
                let _ = app.run_on_main_thread(move || {
                    let _ = go_home(&w, to);
                });
            }
        }
        was = now;
    }
}

/// Window `w` goes to `to`, its home (`home`).
fn go_home(w: &tauri::WebviewWindow, to: tauri::Url) -> tauri::Result<()> {
    offline::went_home(w.label(), &to);
    w.navigate(to)
}

/// How often the app asks the daemon whether it joined or left control.
const JOIN_POLL: Duration = Duration::from_secs(2);

/// Another site, in the person's own browser: control's approval page,
/// Tailscale's admin console, docs. Web pages only: a page (or a frame in
/// one) can't have the system open another program's scheme, a file or a
/// network share.
fn open_outside(url: &tauri::Url) {
    if !matches!(url.scheme(), "http" | "https") {
        eprintln!("arugula: not opening a {}: link outside the app; only http and https ones", url.scheme());
        return;
    }
    open_with_system(url);
}

/// For a page's "Finish in your browser" (#364): control's page and the
/// platform page ask for `url` in the person's browser, which `window.open`
/// can't do for control's own pages (`on_new_window` keeps them in a window).
mod page_open {
    /// Web pages only, as for any link.
    #[tauri::command]
    pub fn open_outside(url: String) -> Result<(), String> {
        let url: tauri::Url = url.parse().map_err(|e| format!("not a URL: {e}"))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(format!("only http and https links open outside the app, not {}:", url.scheme()));
        }
        super::open_outside(&url);
        Ok(())
    }
}

/// A file of the app's own choosing (the daemon's log), in the system's
/// viewer for it.
fn open_file(url: &tauri::Url) {
    debug_assert_eq!(url.scheme(), "file");
    open_with_system(url);
}

/// What the system opens `url` with.
fn open_with_system(url: &tauri::Url) {
    // For tests: write the URL down instead of opening a browser.
    if let Some(log) = std::env::var_os("ARUGULA_OPEN_LOG") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
            let _ = writeln!(f, "{url}");
        }
        return;
    }
    // Windows: the URL handler directly; `cmd /c start` would split it at `&`.
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32.exe");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" })
    };
    if let Err(e) = cmd.arg(url.as_str()).spawn() {
        eprintln!("arugula: opening {url}: {e}");
    }
}

/// The window permissions the bar needs (capabilities/default.json), for
/// control's origin and its platform page's (M157) too: when joined, the
/// window shows those pages, and without them their bar can't move,
/// minimize, maximize or close the window on Linux (#290). Both are only
/// known at run time, and can change (#204), so this runs when a window
/// opens and each time `follow_join` looks.
fn allow_control(app: &AppHandle) {
    static ALLOWED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let mut allowed = ALLOWED.lock().unwrap();
    let control = cloud::control().and_then(|c| c.parse::<tauri::Url>().ok()).map(|c| c.origin().ascii_serialization());
    for origin in platform::window_origins(cloud::control().as_deref(), cloud::platform().as_ref()) {
        if allowed.contains(&origin) {
            continue;
        }
        let mut cap = tauri::ipc::CapabilityBuilder::new(format!("control-{}", allowed.len()))
            .remote(format!("{origin}/*"))
            .window("*")
            .permission("core:window:allow-minimize")
            .permission("core:window:allow-toggle-maximize")
            .permission("core:window:allow-internal-toggle-maximize")
            .permission("core:window:allow-close")
            .permission("core:window:allow-start-dragging");
        // Both pages ask for a step in the person's browser (#364).
        cap = cap.permission("allow-open-outside");
        // Both have chat, whose unread goes on the badge (#498).
        cap = cap.permission("allow-chat-badge");
        // Both have calls, whose bar says when macOS has the microphone off
        // and opens its settings (`mic.rs`, Arugula #2045).
        cap = cap.permission("allow-mic-access").permission("allow-mic-settings");
        // Both have guided sessions on their calls, whose screen this Mac
        // records (`screen.rs`, Arugula #2261).
        for p in screen::PERMISSIONS {
            cap = cap.permission(p);
        }
        // Both reach this machine's daemon through the app, as one of its
        // own windows (`own_daemon.rs`, Arugula #1861): signed in, the
        // window shows the platform page (#2400).
        for p in ["allow-own-daemon", "allow-own-open", "allow-own-send", "allow-own-close"] {
            cap = cap.permission(p);
        }
        // Control's page turns the app's notifications on and off
        // (`notices.rs`); the platform page doesn't.
        if control.as_deref() == Some(origin.as_str()) {
            for p in notices::PERMISSIONS {
                cap = cap.permission(p);
            }
        }
        match app.add_capability(cap) {
            Ok(()) => allowed.push(origin),
            Err(e) => eprintln!("arugula: letting {origin} use its window: {e}"),
        }
    }
}

/// The daemon's page's permissions (capabilities/default.json's, which
/// is for the app's own pages): on the daemon's own origin only, which is
/// known at run time (`addr`), so it's added here, once.
fn allow_daemon(app: &AppHandle) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let mut cap = tauri::ipc::CapabilityBuilder::new("daemon").local(false).window("*");
        for origin in daemon_origins(addr()) {
            cap = cap.remote(format!("{origin}/*"));
        }
        for p in [
            "core:default",
            "core:window:allow-minimize",
            "core:window:allow-toggle-maximize",
            "core:window:allow-internal-toggle-maximize",
            "core:window:allow-close",
            "core:window:allow-start-dragging",
            "allow-chat-badge",
            "allow-mic-access",
            "allow-mic-settings",
            // First run v2's Continue with GitHub (Arugula #2449).
            "allow-first-run-signin",
        ] {
            cap = cap.permission(p);
        }
        if let Err(e) = app.add_capability(cap) {
            eprintln!("arugula: letting the daemon's page at {} use its window: {e}", addr());
        }
    });
}

fn open_window(app: &AppHandle, url: WebviewUrl) -> tauri::Result<tauri::WebviewWindow> {
    allow_daemon(app);
    allow_control(app);
    // A pane popped out (#497, `#pop=`): a window of its own, for another
    // monitor, never a tab of the window it came from; and pane-sized.
    let popped = matches!(&url, WebviewUrl::External(u) if pop_out(u));
    let opens_on = match &url {
        WebviewUrl::External(u) => Some(u.clone()),
        _ => None,
    };
    let n = WINDOWS.fetch_add(1, Ordering::SeqCst);
    let label = format!("w{n}");
    let handle = app.clone();
    let nav = (app.clone(), label.clone());
    let opener = label.clone();
    let mut builder = WebviewWindowBuilder::new(app, label, url);
    if let Some(dir) = profile::dir() {
        builder = builder.data_directory(dir);
    }
    // The client's bar is the titlebar (M46).
    #[cfg(target_os = "macos")]
    {
        builder = builder
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true)
            .tabbing_identifier(&if popped { format!("arugula-pop-{n}") } else { "arugula".into() })
            // Shown once it's set to join the others as a tab.
            .visible(false);
    }
    #[cfg(target_os = "linux")]
    {
        builder = builder.decorations(false);
    }
    let w = builder
        .title("Arugula")
        .inner_size(if popped { 720.0 } else { 1280.0 }, 820.0)
        .initialization_script(cloud::init_script(cloud::control().is_some_and(|c| cloud::signed_in(app, &c))))
        // The microphone and camera for the client's own pages, and the
        // microphone for the platform page's calls (`may_capture`); macOS
        // still asks, once each, for the app. Nobody else's.
        .on_permission_request(|w, kind| match kind {
            tauri::webview::PermissionKind::Microphone | tauri::webview::PermissionKind::Camera
                if w.url().is_ok_and(|u| {
                    may_capture(&u, matches!(kind, tauri::webview::PermissionKind::Camera), cloud::platform().as_ref())
                }) =>
            {
                tauri::webview::PermissionResponse::Allow
            }
            tauri::webview::PermissionKind::Microphone | tauri::webview::PermissionKind::Camera => {
                tauri::webview::PermissionResponse::Deny
            }
            _ => tauri::webview::PermissionResponse::Default,
        })
        // Files dropped on a pane are the page's (M70: uploaded to the
        // pane's host); the webview would otherwise take them itself.
        .disable_drag_drop_handler()
        // A link with target=_blank: the client's own pages (and the
        // platform page's) in a window of ours, anything else in the
        // browser. A webview drops these unless the app handles them.
        .on_new_window(move |url, _| {
            // The platform page (chat, projects), control's page and the
            // daemon's each in one window of their own: a window already
            // showing it goes there and comes forward (#1596, #1661). A
            // link from that page to itself (*Open in a new window*) still
            // opens another.
            if !ours(&url) && !platform_page(&url) {
                open_outside(&url);
                return tauri::webview::NewWindowResponse::Deny;
            }
            let (h, opener) = (handle.clone(), opener.clone());
            let _ = handle.run_on_main_thread(move || {
                let from = h.get_webview_window(&opener).and_then(|w| w.url().ok());
                let page =
                    one_window(&url).filter(|&(page, from_itself)| from_itself || !from.as_ref().is_some_and(page));
                match page.and_then(|(page, _)| showing(&h, page)) {
                    Some(w) => {
                        let _ = w.navigate(url);
                        bring_forward(&w);
                    }
                    None => {
                        let _ = open_window(&h, WebviewUrl::External(url));
                    }
                }
            });
            tauri::webview::NewWindowResponse::Deny
        })
        // macOS: the window's title, which its native tab shows (#323),
        // says what the page is; and a new page hears whether AppKit's tab
        // bar shows. (Linux keeps "Arugula": the tests find the window
        // by it.)
        .on_page_load(|_w, _load| {
            // A new page: the old one's channels to this machine go.
            if let tauri::webview::PageLoadEvent::Started = _load.event() {
                own_daemon::close_window(_w.label());
                // And the screen recording it started (`screen.rs`).
                screen::page_gone(_w.label());
            }
            // The daemon's page in place of control's, which doesn't
            // answer: its notice (`offline.rs`).
            if let tauri::webview::PageLoadEvent::Finished = _load.event() {
                offline::loaded(&_w, _load.url());
            }
            #[cfg(target_os = "macos")]
            if let tauri::webview::PageLoadEvent::Finished = _load.event() {
                let _ = _w.set_title(&title_for(_load.url()));
                tab_bar_reload(&_w);
            }
        })
        // Control's own sign-in (GitHub) can't finish in the window: the
        // app's sign-in takes over. A link away from the daemon, control and
        // its platform page (`platform.rs`): the browser takes it. A block's
        // frame (a port, an editor) stays: on macOS and Linux this hears
        // frames too (`frames.rs`).
        .on_navigation(move |url| {
            if cloud::is_control_signin(url) {
                let (app, label) = nav.clone();
                if let Some(c) = cloud::control() {
                    cloud::set_signed_in(&app, &c, false);
                }
                let a = app.clone();
                let _ = app.run_on_main_thread(move || {
                    if let Some(w) = a.get_webview_window(&label) {
                        let _ = w.navigate(cloud::app_url(cloud::SIGNIN));
                    }
                });
                return false;
            }
            if ours(url) || platform_page(url) || block_frame(url) || own_download(url) {
                return true;
            }
            open_outside(url);
            false
        })
        .build()?;
    let label = w.label().to_owned();
    if let Some(u) = &opens_on {
        offline::went_home(&label, u);
    }
    w.on_window_event(move |e| match e {
        tauri::WindowEvent::Focused(f) => {
            settings::focus_changed(&label, *f);
            updates::focus_changed(*f);
        }
        tauri::WindowEvent::Destroyed => {
            settings::window_gone(&label);
            offline::gone(&label);
            own_daemon::close_window(&label);
            screen::page_gone(&label);
        }
        _ => {}
    });
    #[cfg(target_os = "macos")]
    tab_in(&w, popped);
    // Back from an update's restart on its own: not in front of whatever
    // someone's doing now (#561).
    if !updates::quiet() {
        let _ = w.set_focus();
    }
    Ok(w)
}

/// A pane popped out into a window of its own (#497): control's page's
/// `#pop=`, or the app's `?pop` on a machine's page (#1032).
fn pop_out(url: &tauri::Url) -> bool {
    let in_app = url.path_segments().is_some_and(|mut s| s.any(|s| s == "machines"));
    if in_app {
        url.query_pairs().any(|(k, _)| k == "pop")
    } else {
        url.fragment().is_some_and(|f| f.starts_with("pop="))
    }
}

/// macOS: a new window opens as a tab of the window in front, whatever the
/// system's "Prefer tabs" setting says; a popped-out pane's never does.
#[cfg(target_os = "macos")]
fn tab_in(w: &tauri::WebviewWindow, popped: bool) {
    let Ok(ptr) = w.ns_window() else { return };
    let (ptr, w2) = (ptr as usize, w.clone());
    let _ = w.run_on_main_thread(move || {
        // SAFETY: the window's NSWindow, on the main thread, while it lives.
        let ns = unsafe { &*(ptr as *const objc2_app_kit::NSWindow) };
        ns.setTabbingMode(if popped {
            objc2_app_kit::NSWindowTabbingMode::Disallowed
        } else {
            objc2_app_kit::NSWindowTabbingMode::Preferred
        });
        keep_full_screen_on_escape();
        let _ = w2.show();
        if !updates::quiet() {
            let _ = w2.set_focus();
        }
    });
}

/// macOS: an Escape the page leaves unhandled reaches the window as
/// `cancelOperation:`, and a full-screen NSWindow leaves full screen on it
/// (#392). Safari's way out is the green button, ⌃⌘F or the View menu, so the
/// window ignores it while full screen. tao's `TaoWindow` (registered with
/// the first window, so this runs after one exists) doesn't define the
/// method; adding it overrides NSWindow's, and outside full screen it calls
/// NSWindow's. The page still gets its Escape: this is the responder chain's
/// last stop.
#[cfg(target_os = "macos")]
fn keep_full_screen_on_escape() {
    use objc2::{
        ClassType,
        ffi::class_addMethod,
        runtime::{AnyClass, AnyObject, Imp, Sel},
        sel,
    };
    use objc2_app_kit::{NSWindow, NSWindowStyleMask};
    static ONCE: std::sync::Once = std::sync::Once::new();

    extern "C-unwind" fn cancel_operation(this: &NSWindow, _cmd: Sel, sender: Option<&AnyObject>) {
        if this.styleMask().contains(NSWindowStyleMask::FullScreen) {
            return;
        }
        // SAFETY: NSWindow's own `cancelOperation:`, with the same arguments.
        unsafe { objc2::msg_send![super(this, NSWindow::class()), cancelOperation: sender] }
    }

    ONCE.call_once(|| {
        let Some(class) = AnyClass::get(c"TaoWindow") else { return };
        // SAFETY: `cancel_operation` has the signature of `cancelOperation:`
        // (`v@:@`); the class is tao's, and adds nothing of its own for it.
        unsafe {
            let imp: Imp = std::mem::transmute(cancel_operation as extern "C-unwind" fn(_, _, _));
            class_addMethod(class as *const AnyClass as *mut AnyClass, sel!(cancelOperation:), imp, c"v@:@".as_ptr());
        }
    });
}

/// What a window's title (a native tab's label) says for `url`.
#[cfg(target_os = "macos")]
fn title_for(url: &tauri::Url) -> String {
    if daemons(url) {
        return "This machine".into();
    }
    let control = cloud::control().and_then(|c| c.parse::<tauri::Url>().ok());
    match control {
        Some(c) if c.origin() == url.origin() => c.host_str().unwrap_or("Arugula").to_owned(),
        _ if platform_page(url) => url.host_str().unwrap_or("Arugula").to_owned(),
        _ => "Arugula".into(),
    }
}

/// A window of ours already showing a page `wanted` picks, the focused
/// one first.
fn showing(app: &AppHandle, wanted: impl Fn(&tauri::Url) -> bool) -> Option<tauri::WebviewWindow> {
    let mut found: Vec<_> = app.webview_windows().into_values().filter(|w| w.url().is_ok_and(|u| wanted(&u))).collect();
    found.sort_by_key(|w| !w.is_focused().unwrap_or(false));
    found.into_iter().next()
}

fn bring_forward(w: &tauri::WebviewWindow) {
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
}

/// *Open Arugula*: a window showing home (control's page, or the
/// daemon's) comes forward, else any window, and one opens only when there
/// is none (#323).
fn focus_or_open(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.show();
    let control = cloud::control().and_then(|c| c.parse::<tauri::Url>().ok());
    let home = |u: &tauri::Url| daemons(u) || control.as_ref().is_some_and(|c| c.origin() == u.origin());
    match showing(app, home).or_else(|| showing(app, |_| true)) {
        Some(w) => bring_forward(&w),
        None => {
            let _ = open_window(app, target(app));
        }
    }
}

/// *This machine*: the daemon's own page, whatever home is, unless it
/// doesn't match this app (the setup page). A window already showing it
/// comes forward; another click doesn't add a tab (#323).
fn this_machine(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.show();
    if compat::mismatch().is_some() {
        let _ = open_window(app, target(app));
        return;
    }
    // Asked for: it stays when control answers again (`offline.rs`).
    match showing(app, daemons) {
        Some(w) => {
            offline::keep(&w);
            bring_forward(&w);
        }
        None => {
            if let Ok(w) = open_window(app, WebviewUrl::External(page_at("/"))) {
                offline::keep(&w);
            }
        }
    }
}

/// macOS (#323): once a window has two native tabs AppKit shows its tab
/// bar across the top of the window, over the page (the content runs under
/// the titlebar). The page hears how tall the titlebar and the strip are
/// (`--native-tabs` and `data-native-tabs` on its root), and moves its bar
/// below them; 0 when the strip is gone. AppKit says nothing when it shows
/// or hides the strip (a new tab, *Merge All Windows*, a tab closed), so
/// the app looks a few times a second and tells a page only what changed.
#[cfg(target_os = "macos")]
static TAB_BARS: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);

#[cfg(target_os = "macos")]
fn follow_tab_bars(app: AppHandle) {
    loop {
        std::thread::sleep(Duration::from_millis(400));
        let a = app.clone();
        let _ = app.run_on_main_thread(move || tab_bars(&a));
    }
}

/// On the main thread.
#[cfg(target_os = "macos")]
fn tab_bars(app: &AppHandle) {
    let windows = app.webview_windows();
    let mut shown = TAB_BARS.lock().unwrap();
    let shown = shown.get_or_insert_with(HashMap::new);
    shown.retain(|label, _| windows.contains_key(label));
    for (label, w) in windows {
        let Ok(ptr) = w.ns_window() else { continue };
        // SAFETY: the window's NSWindow, on the main thread, while it lives.
        let ns = unsafe { &*(ptr as *const objc2_app_kit::NSWindow) };
        let strip = ns.tabGroup().is_some_and(|g| g.isTabBarVisible());
        let h = if strip {
            (ns.frame().size.height - ns.contentLayoutRect().size.height).max(0.0).round() as u32
        } else {
            0
        };
        if shown.get(&label) == Some(&h) {
            continue;
        }
        let js = format!(
            "(h => {{ const d = document.documentElement; if (h) {{ d.dataset.nativeTabs = ''; d.style.setProperty('--native-tabs', h + 'px'); }} else {{ delete d.dataset.nativeTabs; d.style.removeProperty('--native-tabs'); }} }})({h})"
        );
        if w.eval(js).is_ok() {
            shown.insert(label, h);
        }
    }
}

/// A new page in `w` knows nothing of the strip: tell it again.
#[cfg(target_os = "macos")]
fn tab_bar_reload(w: &tauri::WebviewWindow) {
    if let Some(shown) = TAB_BARS.lock().unwrap().as_mut() {
        shown.remove(w.label());
    }
    let app = w.app_handle().clone();
    let a = app.clone();
    let _ = app.run_on_main_thread(move || tab_bars(&a));
}

/// Cmd-Shift-W (#323): the focused window goes, with its native tab. (Cmd-W
/// is the page's: it closes a pane.)
fn close_window(app: &AppHandle) {
    if let Some(w) = app.webview_windows().into_values().find(|w| w.is_focused().unwrap_or(false)) {
        let _ = w.close();
    }
}

/// From a notification or an `arugula://pane/` link: the pane, in a
/// window of ours. Not while the daemon and the app don't match: the setup
/// page says why.
fn open_pane(app: &AppHandle, pane: u32) {
    if compat::mismatch().is_some() {
        return focus_or_open(app);
    }
    let url = page_at(&format!("/#pane={pane}"));
    #[cfg(target_os = "macos")]
    let _ = app.show();
    match showing(app, daemons).or_else(|| app.webview_windows().into_values().next()) {
        Some(w) => {
            // Already on the daemon's page: the client opens it (main.tsx),
            // without a reload. Not on Linux (#299): WebKitGTK runs the
            // injected event, but a pane the page already knows never gets
            // shown from it, while one it learns of afterwards (a link's new
            // tab) does. The page loaded at `#pane=N` shows it the way it
            // shows that new tab, from the daemon's state, as notifications
            // did before M46.
            if !cfg!(target_os = "linux") && w.url().is_ok_and(|u| daemons(&u)) {
                let _ = w.eval(format!("dispatchEvent(new CustomEvent('arugula:open-pane', {{ detail: {pane} }}))"));
            } else {
                let _ = w.navigate(url);
            }
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
        None => {
            let _ = open_window(app, WebviewUrl::External(url));
        }
    }
}

#[tauri::command]
fn daemon_status() -> String {
    let why = STATUS.lock().unwrap().clone();
    if !why.is_empty() {
        return why;
    }
    if let Some(m) = compat::mismatch() {
        return m.message();
    }
    match installed(&DAEMON) {
        Some(bin) => format!("Starting {}…", bin.display()),
        None if bundled("arugulad").is_some() => {
            "Installing the newest arugulad (a service that starts at login)…".into()
        }
        None => format!("Nothing answers at {}.", addr()),
    }
}

/// What the setup page is for: a first install, which says what it puts on
/// this machine and waits for Next (Arugula #2398), or a daemon that's only
/// stopped, which goes on by itself. And the OS, for its words.
#[derive(serde::Serialize)]
struct Setup {
    first: bool,
    os: &'static str,
    /// First run v2 is on (Arugula #2448, `first_run_v2`): Next goes to the
    /// new first run, which the daemon's page draws, not to Your work.
    v2: bool,
}

/// Whether First run v2's switch is on here (`arugula_proto::first_run`),
/// read from the state dir: the setup page asks before there's a daemon,
/// and a rehearsal's state dir may hold only it. Every page in the app's
/// windows hears it as `__arugulaApp.firstRunV2` (`cloud::init_script`).
fn first_run_v2() -> bool {
    state_dirs().iter().any(|d| arugula_proto::first_run::v2(d))
}

#[tauri::command]
fn setup() -> Setup {
    // As `start_daemon` decides it; on a Mac, the app's launch agent
    // registered already isn't a first install, linked into ~/.local/bin
    // or not (an app outside Applications links nothing).
    #[cfg(target_os = "macos")]
    let agent = service::registered();
    #[cfg(not(target_os = "macos"))]
    let agent = false;
    Setup {
        first: installed(&DAEMON).is_none() && bundled("arugulad").is_some() && !agent,
        os: std::env::consts::OS,
        v2: first_run_v2(),
    }
}

/// Start or install the daemon, then go to the window's home, unless
/// `wait`: the first install's page stays up for its Next, which calls
/// this again.
#[tauri::command]
async fn retry(app: AppHandle, window: tauri::WebviewWindow, wait: Option<bool>) -> Result<(), String> {
    let r = tauri::async_runtime::spawn_blocking(|| {
        ensure_daemon()?;
        // Answering now: does it speak a protocol this app does?
        compat::check();
        compat::mismatch().map_or(Ok(()), |m| Err(m.message()))
    })
    .await
    .map_err(|e| e.to_string())?;
    *STATUS.lock().unwrap() = r.clone().err().unwrap_or_default();
    r?;
    if wait == Some(true) {
        return Ok(());
    }
    let to = tauri::async_runtime::spawn_blocking(move || home(&app)).await.map_err(|e| e.to_string())?;
    go_home(&window, to).map_err(|e| e.to_string())
}

// ---- notifications

/// What a notification's click opens.
#[derive(Clone)]
enum Click {
    Pane(u32),
    /// Getting started's cloud step, to join control again (#325).
    JoinAgain,
    /// Getting started's agents step, to install an adapter (#335).
    Agents,
    /// What control pushed (`notices.rs`).
    Notice(notices::Tap),
}

impl Click {
    /// Linux and macOS. A Windows toast opens a link instead.
    #[cfg(not(windows))]
    fn open(self, app: &AppHandle) {
        match self {
            Click::Pane(pane) => open_pane(app, pane),
            Click::JoinAgain => daemon::getting_started(app, "cloud"),
            Click::Agents => daemon::getting_started(app, "agents"),
            Click::Notice(tap) => tap.open(app),
        }
    }
}

fn notify(app: &AppHandle, click: Click, title: String, body: String) {
    let app = app.clone();
    std::thread::spawn(move || {
        // Windows: a toast under the app's own id (its Start menu shortcut,
        // which the installer makes, carries it). A click opens
        // `arugula://pane/N` (or a notice's `arugula://notice?n=ID`), which
        // comes back to this app (one instance) as a link, from the popup or
        // the Action Center alike.
        #[cfg(windows)]
        {
            let launch = match &click {
                Click::Pane(pane) => Some(format!("arugula://pane/{pane}")),
                Click::Notice(tap) => Some(tap.link()),
                _ => None,
            };
            if let Some(launch) = launch
                && let Err(e) = toast(&app.config().identifier, &title, &body, &launch)
            {
                eprintln!("arugula: a notification: {e}");
            }
        }
        #[cfg(target_os = "linux")]
        {
            let Ok(handle) = notify_rust::Notification::new()
                .summary(&title)
                .body(&body)
                .appname("Arugula")
                .icon("arugula-desktop")
                .action("default", "Open")
                .show()
            else {
                return;
            };
            handle.wait_for_action(|action| {
                if action == "default" {
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || click.open(&a));
                }
            });
        }
        // macOS: posted and forgotten; its click comes to one delegate
        // (`notify_mac.rs`), so nothing waits here.
        #[cfg(target_os = "macos")]
        {
            let _ = &app; // the delegate has its own
            notify_mac::show(click, &title, &body);
        }
    });
}

/// A Windows toast whose click opens `launch` (an `arugula://` link).
#[cfg(windows)]
fn toast(app_id: &str, title: &str, body: &str, launch: &str) -> windows::core::Result<()> {
    use windows::{
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
        core::HSTRING,
    };
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let xml = format!(
        r#"<toast activationType="protocol" launch="{}"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual></toast>"#,
        esc(launch),
        esc(title),
        esc(body)
    );
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?.Show(&toast)
}

/// The local daemon's panes that need you now, as `watch` last saw them.
static NEEDS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Whether this machine's pane `pane` needs you now (its own notification
/// covers it, `notices.rs`).
fn needs_you(pane: u32) -> bool {
    NEEDS.lock().unwrap().contains(&pane)
}

/// The panes that need you, as `watch` last counted them (the badge's
/// first half).
static NEEDS_N: Mutex<usize> = Mutex::new(0);

/// Chat's unread, as the page last counted it (#498, `chat_badge`): its
/// count (the Chat button's number) and whether anything at all is unread.
static CHAT: Mutex<(usize, bool)> = Mutex::new((0, false));

/// What the Dock (or taskbar) badge says (#498): the panes that need you
/// plus chat's count, as a number; else a dot when chat has only unread
/// that doesn't count (a channel's messages, no mention), as Slack does;
/// else nothing.
fn badge(needs: usize, chat: usize, unread: bool) -> Option<String> {
    match needs + chat {
        0 if unread => Some("\u{2022}".into()),
        0 => None,
        n => Some(n.to_string()),
    }
}

fn set_count(app: &AppHandle, count: usize) {
    *NEEDS_N.lock().unwrap() = count;
    show_badge(app);
}

fn show_badge(app: &AppHandle) {
    let count = *NEEDS_N.lock().unwrap();
    let (chat, unread) = *CHAT.lock().unwrap();
    let label = badge(count, chat, unread);
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        for w in app2.webview_windows().values() {
            // macOS takes a label (the dot); elsewhere only a number.
            #[cfg(target_os = "macos")]
            let _ = w.set_badge_label(label.clone());
            #[cfg(not(target_os = "macos"))]
            let _ = w.set_badge_count(label.as_deref().and_then(|l| l.parse().ok()));
        }
        // The tray is the panes': it says what needs you.
        if let Some(tray) = app2.tray_by_id("arugula") {
            let _ = tray.set_tooltip(Some(if count == 0 {
                "Arugula".to_string()
            } else {
                format!("Arugula: {count} need you")
            }));
            let _ = tray.set_title(Some(if count == 0 { String::new() } else { count.to_string() }));
        }
    });
}

/// Chat's unread, from a page that has chat open (#498): `count` is the
/// Chat button's number (mentions, DMs, rooms set to every message), and
/// `unread` whether anything at all is unread. Every window with chat
/// sends it when it changes; they agree, as they count the same rooms.
mod chat_badge {
    #[tauri::command]
    pub fn chat_badge(app: tauri::AppHandle, count: u32, unread: bool) {
        *super::CHAT.lock().unwrap() = (count as usize, unread);
        super::show_badge(&app);
    }
}

#[cfg(test)]
mod badge_tests {
    use super::badge;

    #[test]
    fn panes_and_mentions_count_and_unread_alone_is_a_dot() {
        assert_eq!(badge(0, 0, false), None);
        assert_eq!(badge(0, 0, true).as_deref(), Some("\u{2022}"));
        assert_eq!(badge(0, 3, true).as_deref(), Some("3"));
        assert_eq!(badge(2, 3, false).as_deref(), Some("5"));
        assert_eq!(badge(1, 0, true).as_deref(), Some("1"));
    }
}

/// Follows the daemon's state over its WebSocket, reconnecting as needed.
fn watch(app: AppHandle) {
    loop {
        if let Err(e) = watch_once(&app) {
            eprintln!("arugula: watching the daemon: {e}");
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

fn watch_once(app: &AppHandle) -> anyhow::Result<()> {
    let sa: SocketAddr = addr().to_socket_addrs()?.next().ok_or_else(|| anyhow::anyhow!("no address"))?;
    let tcp = TcpStream::connect_timeout(&sa, Duration::from_secs(2))?;
    let mut req = tungstenite::client::IntoClientRequest::into_client_request(format!("ws://{}/ws", addr()))?;
    if let Some(b) = bearer() {
        req.headers_mut().insert("authorization", b.parse()?);
    }
    let (mut ws, _) = tungstenite::client(req, tcp).map_err(|e| anyhow::anyhow!("{e}"))?;
    // pane -> needs you; None until the first state, so what already waits
    // at launch shows on the badge without a burst of notifications.
    let mut seen: Option<HashMap<u32, bool>> = None;
    // The whole state comes with hello and layout changes; pane changes
    // (attention among them) come as deltas on it.
    let mut state: Option<State> = None;
    loop {
        let msg = ws.read()?;
        let tungstenite::Message::Text(t) = msg else { continue };
        match serde_json::from_str(&t) {
            Ok(ServerMsg::Hello { state: s, .. }) | Ok(ServerMsg::State { state: s }) => state = Some(s),
            Ok(ServerMsg::Delta { delta }) => match state.as_mut() {
                Some(s) => s.apply(&delta),
                None => continue,
            },
            _ => continue,
        }
        let Some(state) = state.as_ref() else { continue };
        let now: HashMap<u32, bool> =
            state.panes.iter().map(|p| (p.id, p.attention == Attention::NeedsInput)).collect();
        if let Some(before) = &seen {
            // ARUGULA_NOTIFY_FOCUSED=1 notifies even with a window focused (for testing).
            let focused = std::env::var_os("ARUGULA_NOTIFY_FOCUSED").is_none()
                && app.webview_windows().values().any(|w| w.is_focused().unwrap_or(false));
            for p in &state.panes {
                let id = p.id;
                if now[&id] && !before.get(&id).copied().unwrap_or(false) && !focused {
                    let what = p
                        .reason
                        .as_ref()
                        .map(|r| r.headline.clone())
                        .or_else(|| p.command.clone())
                        .unwrap_or_else(|| "needs you".into());
                    notify(app, Click::Pane(id), format!("%{id} needs you"), what);
                }
            }
        }
        set_count(app, now.values().filter(|n| **n).count());
        *NEEDS.lock().unwrap() = now.iter().filter(|(_, n)| **n).map(|(p, _)| *p).collect();
        seen = Some(now);
    }
}

fn main() {
    // Finder throws stderr away: write panics down where they can be found.
    panics::install();
    // And as a crash in the daemon's state, if telemetry is on there (M102):
    // the daemon sends it. Its hook runs first, then the log's.
    if let Some(dir) = arugula_proto::dirs::state_dir() {
        use arugula_proto::telemetry::crash;
        crash::install_hook(crash::Process::Desktop, env!("CARGO_PKG_VERSION"), &dir);
    }
    // `arugula-desktop --agent status|register|unregister|restart`: the
    // daemon's launch agent, for tests and for fixing a Mac by hand.
    #[cfg(target_os = "macos")]
    if std::env::args().nth(1).as_deref() == Some("--agent") {
        let r = match std::env::args().nth(2).as_deref() {
            Some("register") => service::register(),
            Some("unregister") => service::unregister(),
            Some("restart") => service::restart(),
            _ => Ok(()),
        };
        println!("{}", service::status());
        if let Err(e) = r {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    let context = tauri::generate_context!();
    let updater = updates::configured(context.config());
    updates::init(updater);
    updates::started();
    // This start is the app restarting into an update on its own (#561).
    let quiet = updates::Quiet::take(&context.config().identifier);
    let mut builder = tauri::Builder::default();
    // macOS: become the active app only when no other is.
    #[cfg(target_os = "macos")]
    {
        builder = builder.activate_ignoring_other_apps(quiet.is_none());
    }
    builder = builder
        // A second launch: its links (Linux runs the app with the link), or
        // a new window.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            let urls = links::in_args(args);
            if urls.is_empty() {
                let _ = open_window(app, target(app));
            }
            for url in urls {
                links::handle(app, url);
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(settings::plugin());
    builder = builder.plugin(tauri_plugin_dialog::init());
    if updater {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    let builder = builder.invoke_handler(tauri::generate_handler![
        daemon_status,
        setup,
        retry,
        compat::compat,
        compat::compat_fix,
        compat::compat_skip,
        cloud::cloud_status,
        cloud::cloud_signin,
        cloud::cloud_local,
        signin_window::first_run_signin,
        notices::notices_keys,
        notices::notices_start,
        notices::notices_stop,
        notices::notices_state,
        page_open::open_outside,
        own_daemon::own_daemon,
        own_daemon::own_open,
        own_daemon::own_send,
        own_daemon::own_close,
        chat_badge::chat_badge,
        mic::mic_access,
        mic::mic_settings,
        screen::screen_access,
        screen::screen_start,
        screen::screen_stop,
        screen::screen_settings
    ]);
    builder
        .menu(|app| {
            #[cfg(target_os = "macos")]
            {
                // The app menu, and Edit (`EDIT_MENU`, which WKWebView
                // needs a menu for). Not Tauri's default menu: it
                // takes Cmd-W and M, which are the page's. Cmd-Q, H and
                // Option-H are the Mac's (#320): the page doesn't use them,
                // and the terminal never gets Cmd keys. Quitting needs no
                // confirming: the panes are the daemon's and keep running.
                use tauri::menu::{PredefinedMenuItem, Submenu};
                let check = MenuItem::with_id(app, "check-updates", "Check for Updates…", true, None::<&str>)?;
                // Where Mac users look first (#322): the tray icon hides
                // behind the notch on a full menu bar.
                let this = MenuItem::with_id(app, "menu-this", "This machine", true, None::<&str>)?;
                let app_menu = Submenu::with_items(
                    app,
                    "Arugula",
                    true,
                    &[
                        &PredefinedMenuItem::about(app, None, None)?,
                        &check,
                        &this,
                        &daemon::submenu(app)?,
                        &PredefinedMenuItem::separator(app)?,
                        &PredefinedMenuItem::hide(app, Some("Hide Arugula"))?,
                        &PredefinedMenuItem::hide_others(app, None)?,
                        &PredefinedMenuItem::show_all(app, None)?,
                        &PredefinedMenuItem::separator(app)?,
                        // Cmd-W is the page's (a pane); this closes the
                        // window, and its native tab (#323).
                        &MenuItem::with_id(app, "close-window", "Close Window", true, Some("CmdOrCtrl+Shift+W"))?,
                        &PredefinedMenuItem::quit(app, Some("Quit Arugula"))?,
                    ],
                )?;
                let edit = Submenu::new(app, "Edit", true)?;
                for e in EDIT_MENU {
                    edit.append(&match e {
                        Edit::Undo => PredefinedMenuItem::undo(app, None)?,
                        Edit::Redo => PredefinedMenuItem::redo(app, None)?,
                        Edit::Separator => PredefinedMenuItem::separator(app)?,
                        Edit::Cut => PredefinedMenuItem::cut(app, None)?,
                        Edit::Copy => PredefinedMenuItem::copy(app, None)?,
                        Edit::Paste => PredefinedMenuItem::paste(app, None)?,
                        Edit::SelectAll => PredefinedMenuItem::select_all(app, None)?,
                    })?;
                }
                Menu::with_items(app, &[&app_menu, &edit])
            }
            #[cfg(not(target_os = "macos"))]
            Menu::new(app)
        })
        // The app menu's Check for Updates… (#419) and Close Window (#323),
        // macOS; the app menu's, the Dock's and the Daemon submenus' (#322).
        .on_menu_event(|app, e| match e.id().as_ref() {
            "check-updates" => updates::check_now(app),
            "close-window" => close_window(app),
            id => {
                daemon::menu_event(app, id);
            }
        })
        .setup(move |app| {
            #[cfg(target_os = "linux")]
            {
                // GTK opens a menu bar on F10; the page wants the key (S25).
                use gtk::prelude::*;
                if let Some(s) = gtk::Settings::default() {
                    s.set_property("gtk-menu-bar-accel", "");
                }
                // An AppImage has no .desktop file of its own to claim the
                // scheme; the packages do.
                if std::env::var_os("APPIMAGE").is_some() {
                    use tauri_plugin_deep_link::DeepLinkExt;
                    if let Err(e) = app.deep_link().register_all() {
                        eprintln!("arugula: registering arugula:// links: {e}");
                    }
                }
            }
            settings::adopt_old(app.handle());
            profile::init(app.handle());
            #[cfg(target_os = "macos")]
            finder::init(app.handle());
            #[cfg(target_os = "macos")]
            notify_mac::init(app.handle());
            #[cfg(target_os = "macos")]
            std::thread::spawn(|| {
                let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
                // The agent already runs the daemon: `arugulad` and the CLI
                // on PATH all the same (#550).
                if service::registered() {
                    install_cli();
                }
                drop(one);
            });
            compat::check();
            // The hotkey itself once the app is up (settings::start).
            let prefs = settings::load(app.handle());
            match &quiet {
                // The windows it had, on their pages; none when it had none.
                Some(q) => {
                    for url in q.windows(&target(app.handle()), ours) {
                        open_window(app.handle(), url)?;
                    }
                }
                None => {
                    open_window(app.handle(), target(app.handle()))?;
                }
            }
            // Linux: a link the app was started with.
            #[cfg(not(target_os = "macos"))]
            for url in links::in_args(std::env::args()) {
                links::handle(app.handle(), url);
            }
            let open = MenuItem::with_id(app, "open", "Open Arugula", true, None::<&str>)?;
            let new = MenuItem::with_id(app, "new", "New window", true, None::<&str>)?;
            let this = MenuItem::with_id(app, "this", "This machine", true, None::<&str>)?;
            // Not on Windows yet: its daemon is a scheduled task (M59).
            let daemon_menu = if cfg!(windows) { None } else { Some(daemon::submenu(app.handle())?) };
            let hotkey = CheckMenuItem::with_id(
                app,
                "hotkey",
                format!("Global hotkey ({})", prefs.keys()),
                true,
                prefs.hotkey_on,
                None::<&str>,
            )?;
            app.manage(settings::Item(hotkey.clone()));
            let update = MenuItem::with_id(app, "update", "Restart to update", false, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            // Which app this is (#419): there's no other place it shows on
            // Linux and Windows.
            let version = MenuItem::with_id(
                app,
                "version",
                format!("Arugula {}", app.package_info().version),
                false,
                None::<&str>,
            )?;
            let check = MenuItem::with_id(app, "tray-check-updates", "Check for updates…", true, None::<&str>)?;
            let mut items: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = vec![&version, &open, &new, &this];
            if let Some(d) = &daemon_menu {
                items.push(d);
            }
            items.push(&hotkey);
            if updates::enabled() {
                items.push(&check);
                items.push(&update);
            }
            items.push(&quit);
            let hotkey_item = hotkey.clone();
            TrayIconBuilder::with_id("arugula")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Arugula")
                .menu(&Menu::with_items(app, &items)?)
                .on_menu_event(move |app, e| match e.id().as_ref() {
                    "open" => focus_or_open(app),
                    "new" => {
                        let _ = open_window(app, target(app));
                    }
                    "this" => this_machine(app),
                    "hotkey" => {
                        let mut prefs = settings::load(app);
                        prefs.hotkey_on = !prefs.hotkey_on;
                        let on = match settings::apply(app, &prefs) {
                            Ok(()) => prefs.hotkey_on,
                            Err(e) => {
                                eprintln!("arugula: {e}");
                                prefs.hotkey_on = false;
                                false
                            }
                        };
                        settings::save(app, &prefs);
                        let _ = hotkey_item.set_checked(on);
                    }
                    "update" => updates::from_tray(app),
                    "tray-check-updates" => updates::check_now(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;
            app.manage(updates::Item(update));
            if updater {
                updates::start(app.handle().clone());
            } else {
                eprintln!("arugula: this build has no updater key; it doesn't check for updates");
            }
            let handle = app.handle().clone();
            std::thread::Builder::new().name("watch".into()).spawn(move || watch(handle))?;
            notices::resume(app.handle());
            let handle = app.handle().clone();
            std::thread::Builder::new().name("join".into()).spawn(move || follow_join(handle))?;
            let handle = app.handle().clone();
            std::thread::Builder::new().name("offline".into()).spawn(move || offline::follow(handle))?;
            if !cfg!(windows) {
                let handle = app.handle().clone();
                std::thread::Builder::new().name("daemon".into()).spawn(move || daemon::follow(handle))?;
            }
            #[cfg(target_os = "macos")]
            {
                let handle = app.handle().clone();
                std::thread::Builder::new().name("tab-bars".into()).spawn(move || follow_tab_bars(handle))?;
            }
            #[cfg(target_os = "macos")]
            daemon::dock::init(app.handle());
            Ok(())
        })
        .build(context)
        .expect("Arugula desktop")
        .run(|app, event| match event {
            tauri::RunEvent::Ready => settings::start(app),
            // macOS: stay in the Dock with no windows, as Mac apps do.
            // Linux: stay in the tray while the global hotkey is on.
            tauri::RunEvent::ExitRequested { code: None, api, .. }
                if cfg!(target_os = "macos") || settings::load(app).hotkey_on =>
            {
                api.prevent_exit()
            }
            // A screen recording is stopped, so its file is written (`screen.rs`).
            tauri::RunEvent::Exit => screen::stop_any(),
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { has_visible_windows: false, .. } => focus_or_open(app),
            // macOS: an arugula:// link (the app started for it, or was
            // running); a folder dropped on the app or opened with it, a new
            // tab there; a .command file, run in a new tab (M47).
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Opened { urls } => {
                for url in urls {
                    match url.scheme() {
                        "file" => match url.to_file_path() {
                            Ok(p) if p.is_dir() => links::open_dir(app, &p),
                            Ok(p) => links::run_file(app, &p),
                            Err(()) => eprintln!("arugula: not a file this app opens: {url}"),
                        },
                        _ => links::handle(app, url.to_string()),
                    }
                }
            }
            _ => {}
        });
}

/// The macOS Edit menu's items, each a standard role. WKWebView does only
/// the edits a menu item asks for: one missing here is a key that does
/// nothing in every text field (Cmd-X, Cmd-Z and Cmd-Shift-Z did nothing
/// until Arugula #2044).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
enum Edit {
    Undo,
    Redo,
    Separator,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const EDIT_MENU: [Edit; 7] =
    [Edit::Undo, Edit::Redo, Edit::Separator, Edit::Cut, Edit::Copy, Edit::Paste, Edit::SelectAll];

#[cfg(test)]
mod tests {
    use arugula_proto::service::{APP_ID, APP_LABEL};

    /// Every text field's edits work in the app on a Mac: undo, redo, cut,
    /// copy, paste and select all each have their item, in the Mac's order
    /// (Arugula #2044).
    #[test]
    fn the_edit_menu_has_every_edit() {
        use super::{EDIT_MENU, Edit::*};
        assert_eq!(EDIT_MENU, [Undo, Redo, Separator, Cut, Copy, Paste, SelectAll]);
    }

    /// A pane popped out is a window of its own, from control's page and
    /// from the app; nothing else is (#1032).
    #[test]
    fn a_popped_out_pane_is_its_own_window() {
        let pop = |u: &str| super::pop_out(&tauri::Url::parse(u).unwrap());
        assert!(pop("https://control.arugula.io/#pop=da5b.9"));
        assert!(pop("https://control.arugula.io/#pop=9"));
        assert!(pop("https://app.arugula.io/machines/da5b786733ac?pane=9&pop"));
        assert!(pop("https://app.arugula.io/machines?pane=9&pop"));
        assert!(pop("https://app.arugula.io/p/prj_1234/machines/da5b786733ac-mini?pane=9&pop"));
        assert!(!pop("https://app.arugula.io/machines/da5b786733ac?pane=9"));
        assert!(!pop("https://app.arugula.io/machines?pane=9&popular"));
        assert!(pop("https://app.arugula.io/#pop=9"));
        assert!(!pop("https://control.arugula.io/#pane=da5b.9"));
    }

    /// "Just this machine" opens the daemon's page, signed in or not; else
    /// a joined machine opens control's page, or the sign-in.
    #[test]
    fn home_follows_just_this_machine() {
        use super::{Home, home_of};
        let c = "https://control.arugula.io";
        let on = |_: &str| true;
        let off = |_: &str| false;
        assert_eq!(home_of(None, on, on), Home::Page);
        assert_eq!(home_of(None, off, off), Home::Page);
        assert_eq!(home_of(Some(c), off, off), Home::SignIn);
        assert_eq!(home_of(Some(c), off, on), Home::Control(c.into()));
        assert_eq!(home_of(Some(c), on, off), Home::Page);
        assert_eq!(home_of(Some(c), on, on), Home::Page);
        // Chosen for another control: this one's sign-in.
        let settings =
            crate::settings::Settings { local_only: Some("https://old.example".into()), ..Default::default() };
        assert_eq!(home_of(Some(c), |c| settings.local_only_on(c), off), Home::SignIn);
    }

    fn file(p: &str) -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(p)).unwrap()
    }

    /// The identifier and the launch agent's names live in tauri.conf.json
    /// and the plist as well as in proto: they agree.
    #[test]
    fn the_names_agree() {
        let conf: serde_json::Value = serde_json::from_str(&file("tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], APP_ID);
        assert_eq!(conf["productName"], "Arugula");
        let plist_name = format!("{APP_LABEL}.plist");
        let files = &conf["bundle"]["macOS"]["files"];
        assert_eq!(files[format!("Library/LaunchAgents/{plist_name}")], format!("macos/{plist_name}"));
        let plist = file(&format!("macos/{plist_name}"));
        assert!(plist.contains(&format!("<key>Label</key>\n  <string>{APP_LABEL}</string>")), "{plist}");
        assert!(plist.contains(&format!("<string>{APP_ID}</string>")), "{plist}");
        assert_eq!(conf["plugins"]["deep-link"]["desktop"]["schemes"], serde_json::json!(["arugula"]));
    }

    /// The platform page's calls have the microphone (Arugula #2045), on
    /// control's platform origin exactly, and never the camera.
    #[test]
    fn the_platform_page_may_have_the_microphone_and_only_it() {
        let platform = tauri::Url::parse("https://app.arugula.io").unwrap();
        let may = |u: &str, camera: bool| super::may_capture(&tauri::Url::parse(u).unwrap(), camera, Some(&platform));
        assert!(may("https://app.arugula.io/p/prj_1/chat/ch_1", false));
        assert!(may("https://app.arugula.io:443/", false));
        assert!(!may("https://app.arugula.io/", true), "no camera: the scanner isn't there");
        for not in [
            "http://app.arugula.io/",
            "https://app.arugula.io:8443/",
            "https://x.app.arugula.io/",
            "https://app.arugula.io.evil.com/",
            "https://example.com/",
        ] {
            assert!(!may(not, false), "{not}");
        }
        // No platform page said: none.
        assert!(!super::may_capture(&tauri::Url::parse("https://app.arugula.io/").unwrap(), false, None));
        // The app's own pages keep both.
        let addr = super::addr();
        assert!(may(&format!("http://{addr}/"), false));
        assert!(may(&format!("http://{addr}/"), true));
    }

    /// The pages that stay in a window: the daemon's, the app's own, and
    /// the empty and `srcdoc` frames; never a `data:` or `blob:` page.
    #[test]
    fn ours_is_the_daemons_page_and_the_apps() {
        let ours = |u: &str| super::ours(&tauri::Url::parse(u).unwrap());
        let addr = super::addr();
        // Another port on the same host: not the daemon's.
        let (host, port) = addr.rsplit_once(':').unwrap();
        let other = format!("{host}:{}", port.parse::<u16>().unwrap().wrapping_add(1));
        assert!(ours(&format!("http://{addr}/")));
        assert!(!ours(&format!("http://{other}/")));
        assert!(ours(&format!("http://{addr}/auth?token=x&next=/")));
        assert!(ours("tauri://localhost/index.html"));
        assert!(ours("http://tauri.localhost/index.html"));
        assert!(ours("about:blank"));
        assert!(ours("about:srcdoc"));
        for not in [
            "about:config",
            "data:text/html,<p>hi",
            "data:text/html;base64,PHA+aGk=",
            "blob:null/0c6b6a51-e5d2-4c4c-9a73-7b1f2e2c1b1a",
            "blob:https://example.com/0c6b6a51-e5d2-4c4c-9a73-7b1f2e2c1b1a",
            "https://example.com/",
            "file:///etc/passwd",
        ] {
            assert!(!ours(not), "{not}");
        }
        // A file our page made to save goes through; nobody else's.
        let download = |u: &str| super::own_download(&tauri::Url::parse(u).unwrap());
        assert!(download(&format!("blob:http://{addr}/0c6b6a51-e5d2-4c4c-9a73-7b1f2e2c1b1a")));
        assert!(!download("blob:https://example.com/0c6b6a51-e5d2-4c4c-9a73-7b1f2e2c1b1a"));
        assert!(!download(&format!("blob:http://{other}/0c6b6a51-e5d2-4c4c-9a73-7b1f2e2c1b1a")));
        assert!(!download("blob:null/0c6b6a51-e5d2-4c4c-9a73-7b1f2e2c1b1a"));
        assert!(!download("data:text/html,<p>hi"));
        assert!(!download(&format!("http://{addr}/")));
    }

    /// The daemon's page gets the window's permissions on its own port,
    /// and the app's capability files name no loopback port at all.
    #[test]
    fn only_the_daemons_port_gets_its_permissions() {
        assert_eq!(super::daemon_origins("127.0.0.1:7681"), ["http://127.0.0.1:7681", "http://localhost:7681"]);
        assert_eq!(super::daemon_origins("localhost:7690"), ["http://localhost:7690"]);
        assert_eq!(super::daemon_origins("[::1]:7681"), ["http://[::1]:7681", "http://localhost:7681"]);
        for f in std::fs::read_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities")).unwrap() {
            let path = f.unwrap().path();
            let cap: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert!(cap.get("remote").is_none(), "{}: remote pages get theirs at run time", path.display());
        }
    }

    /// Pages hand the browser web links only: no other program's scheme,
    /// no file or network share.
    #[test]
    fn only_web_links_leave_the_app() {
        let log = std::env::temp_dir().join(format!("arugula-opened-{}", std::process::id()));
        let _ = std::fs::remove_file(&log);
        // SAFETY: the only test that reads or writes this variable.
        unsafe { std::env::set_var("ARUGULA_OPEN_LOG", &log) };
        for url in [
            "https://example.com/a",
            "http://example.com/b",
            "file:///etc/passwd",
            "smb://host/share",
            "x-other-app:run",
        ] {
            super::open_outside(&url.parse().unwrap());
        }
        unsafe { std::env::remove_var("ARUGULA_OPEN_LOG") };
        let opened = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::remove_file(&log);
        assert_eq!(opened, "https://example.com/a\nhttp://example.com/b\n");
    }

    /// #505: the daemon's state under its new name, else its old one.
    #[test]
    fn reads_the_state_under_either_name() {
        let base = std::env::temp_dir().join(format!("arugula-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        // SAFETY: this test alone touches these variables.
        unsafe {
            std::env::remove_var("ARUGULA_STATE_DIR");
            std::env::set_var("XDG_STATE_HOME", &base);
        }
        if cfg!(windows) {
            return;
        }
        assert_eq!(super::state_dirs(), [base.join("arugula"), base.join("illogical")]);
        std::fs::create_dir_all(base.join("illogical")).unwrap();
        std::fs::write(base.join("illogical/listen"), "127.0.0.1:1").unwrap();
        assert_eq!(super::state_file("listen"), Some(base.join("illogical/listen")));
        std::fs::create_dir_all(base.join("arugula")).unwrap();
        std::fs::write(base.join("arugula/listen"), "127.0.0.1:2").unwrap();
        assert_eq!(super::state_file("listen"), Some(base.join("arugula/listen")));
        assert_eq!(super::state_file("local-token"), None);
        // First run v2's switch (Arugula #2448): off, the pages' script is
        // as it was; its file in either state dir turns it on for them.
        assert!(!super::first_run_v2());
        assert!(!super::cloud::init_script(false).contains("firstRunV2"));
        std::fs::write(base.join("illogical").join(arugula_proto::first_run::FILE), "").unwrap();
        assert!(super::first_run_v2());
        assert!(super::cloud::init_script(false).contains("signedIn: false, firstRunV2: true };"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
