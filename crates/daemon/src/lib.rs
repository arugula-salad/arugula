//! arugulad-base: the daemon, as a library. `arugulad` (crates/arugulad)
//! is its binary: it calls [`main`] with its version. The daemon owns the
//! terminals; clients attach over WebSocket.

mod access;
pub mod acting;
mod acl {
    pub(crate) use crate::acl_api as api;
    pub use arugula_mux::acl::*;
}
mod acl_api;
pub mod acp_agents;
pub mod agent;
pub mod agent_mentions;
pub mod approvals;
use arugula_mux::agentenv;
pub mod api;
pub mod args;
mod authz;
use arugula_mux::block;
mod block_calls;
mod block_channel;
pub mod browser;
mod callers;
pub mod calls;
pub mod characters;
mod chat_readers;
pub mod chief;
pub mod chief_recipe;
use arugula_mux::classify;
pub mod control;
// Windows panes on a pseudoconsole (M56).
#[cfg(windows)]
use arugula_mux::conpty;
pub mod doc_shares;
pub mod e2e;
pub mod editors;
pub mod features;
pub mod feedback;
pub mod forge_wait;
pub mod forges;
pub mod fs;
pub mod git_remote;
pub mod guided_clips;
// The gates a forge block and Labs' blocks raise.
pub mod gate;
mod hand;
use arugula_mux::heap;
use arugula_mux::history;
#[cfg(unix)]
use arugula_mux::holder;
// The pane host on Windows (M58): the shim's part there.
#[cfg(windows)]
use arugula_mux::host;
pub mod hosted;
pub mod hosts;
pub mod http1;
pub mod install;
pub mod work;
pub mod worktree;
use arugula_mux::inventory;
pub mod invite;
use arugula_mux::keys;
pub mod lab_flags;
// What the base asks of Labs (crates/arugulad-labs), which registers it.
pub mod lab_hooks;
pub mod ladder;
mod listening;
pub mod local_watches;
mod localauth;
mod machine_sessions;
mod machine_token;
pub mod mcp;
mod remote_log;
pub mod schedules;
pub mod watch_owners;
use arugula_mux::mux;
pub mod ops;
use arugula_mux::osc;
use arugula_mux::pane;
mod pane_asks;
#[cfg_attr(not(feature = "labs"), allow(dead_code))]
pub mod peer;
use arugula_mux::perm;
// The local socket on Windows: a named pipe (M56).
#[cfg(windows)]
mod pipe;
pub mod ports;
pub mod provider_gate;
mod public_preview;
use arugula_mux::procinfo;
use arugula_mux::provider;
pub mod board_attach;
pub mod board_block;
mod board_state;
pub mod embed_block;
pub mod push;
pub mod relay_ws;
pub mod review;
pub mod roots;
pub mod rules;
mod selfupdate;
pub mod server;
mod session_card;
mod session_holds;
mod session_project;
mod setup;
mod share;
mod team_chat;
mod turn_failures;
use arugula_mux::shellenv;
use arugula_mux::shellint;
#[cfg(unix)]
use arugula_mux::shim;
pub mod sites;
pub mod task;
use arugula_mux::store;
pub mod subcommands;
use arugula_mux::sys;
pub(crate) use arugula_mux::sys::home;
#[cfg(unix)]
pub mod build_dirs;
pub mod tailscale;
pub mod telemetry;
mod tls;
mod update;
#[cfg(unix)]
pub mod upload;

use std::{net::SocketAddr, path::PathBuf, sync::Arc};

use args::{Args, BlockArgs, Command, RunArgs};
use axum::serve::ListenerExt;
use clap::FromArgMatches;
use tracing::{info, warn};

/// Start serving block sites, if asked to. Without `--block-listen` the
/// registry is still installed, with no listener (M50): blocks then show
/// through control's block origins while this daemon is joined to a
/// control that has a block domain, and not on this daemon's own page.
fn start_sites(
    b: &BlockArgs,
    app: &access::Access,
    owner: Option<String>,
    listen: SocketAddr,
    state_dir: &std::path::Path,
) -> anyhow::Result<()> {
    let Some(mut addr) = b.block_listen else {
        sites::install(sites::Settings {
            scheme: sites::Scheme::Channel,
            owner,
            app_origins: app.origins(),
            reserved: vec![listen.port()],
        });
        return Ok(());
    };
    // Port 0: bound now, so blocks are named with the port it got (#67).
    let mut bound = None;
    if addr.port() == 0 {
        let l = std::net::TcpListener::bind(addr).map_err(|e| anyhow::anyhow!("can't listen on {addr}: {e}"))?;
        l.set_nonblocking(true)?;
        addr = l.local_addr()?;
        bound = Some(l);
        if let Err(e) = store::write_atomic(&state_dir.join("block-listen"), addr.to_string().as_bytes()) {
            warn!(error = %e, "can't record the block sites' address");
        }
    }
    let (scheme, tls) = match &b.block_domain {
        None => {
            if !addr.ip().is_loopback() {
                anyhow::bail!("--block-listen {addr}: without --block-domain, block sites are loopback only");
            }
            (sites::Scheme::Dev { port: addr.port() }, None)
        }
        Some(domain) => {
            let domain = domain.trim_matches('.').to_ascii_lowercase();
            let store = match (&b.block_cert, &b.block_key, &b.block_acme_cloudflare_token_file) {
                (Some(cert), Some(key), _) => {
                    let store = tls::CertStore::new(cert.clone(), key.clone());
                    store.load()?;
                    crate::task::spawn(store.clone().watch());
                    store
                }
                (_, _, Some(token)) => {
                    let directory = match b.block_acme_directory.as_str() {
                        "staging" => tls::LETS_ENCRYPT_STAGING.to_owned(),
                        d => d.to_owned(),
                    };
                    let acme = tls::Acme {
                        domain: domain.clone(),
                        email: b.block_acme_email.clone(),
                        directory,
                        dir: state_dir.join("acme"),
                        dns: tls::Cloudflare::from_file(token)?,
                    };
                    let store = tls::CertStore::new(acme.cert_file(), acme.key_file());
                    crate::task::spawn(acme.run(store.clone()));
                    store
                }
                _ => anyhow::bail!(
                    "--block-domain needs a certificate: --block-cert/--block-key or --block-acme-cloudflare-token-file"
                ),
            };
            if owner.is_none() {
                warn!("no tailnet owner: block sites will refuse everyone");
            }
            (sites::Scheme::Tailnet { domain, port: addr.port() }, Some(tls::server_config(store)?))
        }
    };
    let settings =
        sites::Settings { scheme, owner, app_origins: app.origins(), reserved: vec![listen.port(), addr.port()] };
    // Known before any block is restored; served once the address is up.
    let sites = sites::install(settings);
    crate::task::spawn(async move {
        // The tailnet address may not be up yet at boot.
        let listener = loop {
            if let Some(l) = bound.take() {
                match tokio::net::TcpListener::from_std(l) {
                    Ok(l) => break l,
                    Err(e) => warn!(%addr, error = %e, "can't serve block sites"),
                }
            }
            match tokio::net::TcpListener::bind(addr).await {
                Ok(l) => break l,
                Err(e) => {
                    warn!(%addr, error = %e, "can't listen for block sites yet");
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                }
            }
        };
        info!(%addr, "serving block sites");
        sites::serve(sites, listener, tls).await;
    });
    Ok(())
}

/// No uploads on Windows: nothing to forget when a pane closes.
#[cfg(not(unix))]
#[derive(Debug)]
struct NoUploads;

#[cfg(not(unix))]
impl mux::PaneGone for NoUploads {
    fn forget(&self, _pane: arugula_proto::PaneId) {}

    fn forget_on(&self, _provider: Arc<dyn provider::Provider>, _sprite: String, _pane: arugula_proto::PaneId) {}
}

/// The background tasks that run for the daemon's lifetime.
fn start_background(app: &std::sync::Arc<server::App>) {
    // Control hears what the agent blocks' rows on a board should say.
    crate::task::spawn(board_state::keep_reporting(app.clone()));
    // Arugula #2173: a call this machine transcribed that ended with no
    // summary (it restarted or updated mid-call) gets one.
    if calls::can(app.control.state_dir()) {
        calls::catch_up_summaries(app, calls::summaries_first());
        // Arugula #2281: a call's worker is built and its models loaded
        // now, never on a call.
        calls::warm(app);
    }
    // M70: uploads older than a day go, from now.
    #[cfg(unix)]
    crate::task::spawn(upload::keep_sweeping());
    // #1410: agents' build folders that no worktree or session owns go.
    #[cfg(unix)]
    crate::task::spawn(build_dirs::keep_sweeping(app.clone()));
}

/// A random name for this daemon's state directory, kept in it: the
/// machines it creates carry it, so it never sweeps away another daemon's.
fn daemon_id(store: &store::StateDir) -> String {
    let path = store.root().join("daemon-id");
    if let Ok(id) = std::fs::read_to_string(&path)
        && !id.trim().is_empty()
    {
        return id.trim().to_owned();
    }
    let b = push::random::<4>();
    let id: String = b.iter().map(|x| format!("{x:02x}")).collect();
    if let Err(e) = store::write_atomic(&path, id.as_bytes()) {
        warn!(error = %e, "can't save the daemon id");
    }
    id
}

/// `$SHELL`, else the login shell from the user database: launchd and some
/// service managers don't set `$SHELL`, and macOS's `/bin/bash` is 3.2.
/// Windows: PowerShell 7 if it's installed, else Windows PowerShell, else
/// `%COMSPEC%` (cmd).
#[cfg(windows)]
fn login_shell() -> String {
    let on_path =
        |exe: &str| std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(exe).is_file()));
    for exe in ["pwsh.exe", "powershell.exe"] {
        if on_path(exe) {
            return exe.trim_end_matches(".exe").into();
        }
    }
    std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into())
}

/// What the login shell starts with: a login shell on Unix; PowerShell
/// without its banner.
fn login_args(shell: &str) -> Vec<String> {
    if cfg!(windows) {
        let name = std::path::Path::new(shell).file_stem().map(|s| s.to_string_lossy().to_lowercase());
        return match name.as_deref() {
            Some("pwsh" | "powershell") => vec!["-NoLogo".into()],
            _ => vec![],
        };
    }
    vec!["-l".into()]
}

#[cfg(unix)]
fn login_shell() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let user = nix::unistd::User::from_uid(nix::unistd::getuid()).ok()??;
            Some(user.shell.to_string_lossy().into_owned()).filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "/bin/bash".into())
}

/// The CLI's socket: `sock` in the state directory, unless that path is too
/// long for a Unix socket (about 108 bytes); then `sock` in a directory of
/// our own (0700) in `$XDG_RUNTIME_DIR` (else /tmp), named by a hash of the
/// state directory, recorded in `sock.path`.
#[cfg(unix)]
fn socket_path(state_dir: &std::path::Path) -> anyhow::Result<PathBuf> {
    let plain = state_dir.join("sock");
    let record = state_dir.join("sock.path");
    if plain.as_os_str().len() < 100 {
        let _ = std::fs::remove_file(record);
        return Ok(plain);
    }
    // FNV-1a: stable across runs, unlike std's hasher.
    let hash = state_dir
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let uid = nix::unistd::geteuid().as_raw();
    let dir = base.join(format!("arugula-{uid}-{hash:016x}"));
    private_socket_dir(&dir)?;
    let socket = dir.join("sock");
    if let Err(e) = store::write_atomic(&record, socket.as_os_str().as_encoded_bytes()) {
        warn!(error = %e, "can't record the socket's path");
    }
    Ok(socket)
}

/// Windows: a named pipe, named by a hash of the state directory (so test
/// daemons with their own state each have one), recorded in `sock.path`
/// for the CLI.
#[cfg(windows)]
fn socket_path(state_dir: &std::path::Path) -> anyhow::Result<PathBuf> {
    let hash = state_dir
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
    let user = std::env::var("USERNAME").unwrap_or_default().to_lowercase();
    let user: String = user.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    let pipe = PathBuf::from(format!(r"\\.\pipe\arugula-{user}-{hash:016x}"));
    if let Err(e) = store::write_atomic(&state_dir.join("sock.path"), pipe.as_os_str().as_encoded_bytes()) {
        warn!(error = %e, "can't record the socket's path");
    }
    Ok(pipe)
}

/// `dir`, made 0700, or there already as a directory (not a link) of ours,
/// made 0700: in a shared directory like /tmp, one someone else made first
/// is refused, never used.
#[cfg(unix)]
fn private_socket_dir(dir: &std::path::Path) -> anyhow::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    match std::fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => anyhow::bail!("can't make {}: {e}", dir.display()),
    }
    let m = std::fs::symlink_metadata(dir)?;
    if !m.file_type().is_dir() || m.uid() != nix::unistd::geteuid().as_raw() {
        anyhow::bail!("{} isn't a directory of this account's: remove it and start again", dir.display());
    }
    if m.mode() & 0o077 != 0 {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// A daemon is listening on `state_dir`'s CLI socket.
#[cfg(unix)]
fn daemon_running(state_dir: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStringExt;
    let path = std::fs::read(state_dir.join("sock.path"))
        .map(|b| PathBuf::from(std::ffi::OsString::from_vec(b)))
        .unwrap_or_else(|_| state_dir.join("sock"));
    std::os::unix::net::UnixStream::connect(path).is_ok()
}

/// `<state>/editors/sock`, in a 0700 directory with nothing else in it, for
/// a dev container to mount (M28).
#[cfg(unix)]
fn editors_socket(state_dir: &std::path::Path) -> std::io::Result<tokio::net::UnixListener> {
    use std::os::unix::fs::PermissionsExt;
    let dir = state_dir.join("editors");
    std::fs::create_dir_all(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    let sock = dir.join("sock");
    let _ = std::fs::remove_file(&sock);
    let l = tokio::net::UnixListener::bind(&sock)?;
    std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600))?;
    Ok(l)
}

/// Windows: beside the desktop app, which its installer puts in
/// %LOCALAPPDATA%\arugula (M54). A machine set up as illogical has its
/// `illogical` one moved there.
fn default_state_dir() -> PathBuf {
    arugula_proto::dirs::default_state_dir().unwrap_or_else(|| home().join(".local/state/arugula"))
}

/// A daemon is serving `state_dir`'s named pipe.
#[cfg(windows)]
fn daemon_running(state_dir: &std::path::Path) -> bool {
    std::fs::read_to_string(state_dir.join("sock.path")).is_ok_and(|p| pipe::answering(p.trim()))
}

/// This computer's name, for joining.
pub fn hostname() -> Option<String> {
    #[cfg(unix)]
    return nix::unistd::gethostname().ok().and_then(|h| h.into_string().ok());
    #[cfg(not(unix))]
    std::env::var("COMPUTERNAME").ok()
}

/// `ARUGULA_LOG_FILE` (or `--log-file`): stdout and stderr appended to
/// that file (a leading `~/` is the home directory). The desktop app's
/// launch agent sets it (M46): launchd can't put a log in each user's home
/// itself; Windows' logon task passes the flag (M59).
fn log_to_file(argv: &[String]) {
    let flag = argv.iter().position(|a| a == "--log-file").and_then(|i| argv.get(i + 1)).map(std::ffi::OsString::from);
    let Some(path) = flag.or_else(|| std::env::var_os("ARUGULA_LOG_FILE")).filter(|p| !p.is_empty()) else {
        return;
    };
    let path = PathBuf::from(path);
    let path = match path.strip_prefix("~") {
        Ok(rest) => home().join(rest),
        Err(_) => path,
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else { return };
    #[cfg(unix)]
    {
        let _ = nix::unistd::dup2_stdout(&f);
        let _ = nix::unistd::dup2_stderr(&f);
    }
    // Windows: the std handles become the file (std's stdout and stderr
    // look them up on every write). It stays open for the process's life.
    #[cfg(windows)]
    {
        use std::os::windows::io::IntoRawHandle;
        use windows_sys::Win32::System::Console::{STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle};
        let h = f.into_raw_handle();
        // SAFETY: a handle we own and never close.
        unsafe {
            SetStdHandle(STD_OUTPUT_HANDLE, h);
            SetStdHandle(STD_ERROR_HANDLE, h);
        }
    }
    // Panes don't inherit it.
    unsafe { std::env::remove_var("ARUGULA_LOG_FILE") };
}

/// The daemon: the binary's `main`, given the release it is (its
/// `CARGO_PKG_VERSION`).
pub fn main(version: &'static str) -> anyhow::Result<()> {
    // The libraries are 0.0.0 (a release rebuilds only the binaries): what
    // they report as the version is the binary's.
    arugula_core::version::set(version);
    arugula_vt::set_version(version);
    // A closed pipe (`| head`) ends the process quietly, not with a panic
    // from `println!` (#682): Rust starts with SIGPIPE ignored. The daemon
    // itself ignores it again before it serves (below).
    // SAFETY: nothing else runs yet, and SIG_DFL is no handler.
    #[cfg(unix)]
    unsafe {
        let _ = nix::sys::signal::signal(nix::sys::signal::Signal::SIGPIPE, nix::sys::signal::SigHandler::SigDfl);
    }
    // The pane shim forks, so it runs before any threads exist.
    let argv: Vec<String> = std::env::args().collect();
    #[cfg(unix)]
    if argv.get(1).map(String::as_str) == Some("_shim") {
        shim::run(&argv[2..]);
    }
    // A feature crate's own program (the deploy drivers, `_planter` and
    // the rest, as a deploy's run user; a hosted box's `_reseed` and
    // `_seal`, as root): nothing else of the daemon runs.
    if let Some(run) = subcommands::find(&argv) {
        run(&argv[2..]);
    }
    #[cfg(windows)]
    if argv.get(1).map(String::as_str) == Some("_host") {
        host::run(&argv[2..]);
    }
    // Before anything opens a file in them (Windows won't move a folder
    // with one open): illogical's directories, under Arugula's name (#509).
    arugula_proto::dirs::migrate();
    // The macOS app's agent, onto a newer daemon an update put in place.
    #[cfg(target_os = "macos")]
    selfupdate::hand_on();
    // The app's agent runs it with no flags; `arugulad install` keeps
    // them for it (#550).
    #[cfg(target_os = "macos")]
    let argv = install::app_agent_argv(argv, std::env::var("XPC_SERVICE_NAME").ok().as_deref(), &default_state_dir());
    log_to_file(&argv);
    // Colours only for a terminal: not in a log file or the journal.
    tracing_subscriber::fmt()
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stdout()))
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "arugulad=info,arugula_mux=info".into()),
        )
        .init();
    // The editor's own (`_vsix`, Arugula's VS Code extension for the
    // marketplaces; `_ide_relay`, Claude Code's IDE connections, kept
    // across daemon restarts, M28).
    if let Some(r) = editors::subcommand(&argv) {
        return r;
    }
    let args = Args::from_arg_matches(&args::labs_command(args::labs_here()).get_matches_from(&argv))
        .unwrap_or_else(|e| e.exit());
    // A panic is written down as a crash, if telemetry is on (M102).
    use arugula_proto::telemetry::crash;
    let crash_dir = args.run.state_dir.clone().unwrap_or_else(default_state_dir);
    crash::install_hook(crash::Process::Daemon, version, &crash_dir);
    // A debug build crashes as it starts, for the live check (M106).
    #[cfg(debug_assertions)]
    if args.command.is_none() && std::env::var_os(crash::TEST_PANIC_ENV).is_some_and(|v| !v.is_empty() && v != "0") {
        panic!("{} is set: crashing as asked", crash::TEST_PANIC_ENV);
    }
    match args.command {
        Some(Command::Install { no_service: true, .. }) => install::binaries_only(),
        Some(Command::Install { no_start, reset_args, system, daemon_args, .. }) => {
            install::install(!no_start, &daemon_args, reset_args, system)
        }
        Some(Command::Uninstall) => install::uninstall(),
        Some(Command::Update { yes }) => selfupdate::cli(yes, &args.run.update_url),
        Some(Command::Join { url, token, name, team, account, remote_input, state_dir }) => {
            let name = name.unwrap_or_else(|| hostname().unwrap_or_else(|| "arugula".into()));
            let dir = state_dir.unwrap_or_else(default_state_dir);
            join_remote_input(&dir, remote_input.as_deref())?;
            let rt = tokio::runtime::Runtime::new()?;
            match token {
                // aru-141: at once, on control's word.
                Some(t) => rt.block_on(control::join_with_token(&url, &name, &t, &dir))?,
                None => rt.block_on(control::join(&url, &name, team.as_deref(), account.as_deref(), &dir))?,
            }
            say_remote_input(&dir);
            if daemon_running(&dir) {
                println!("  The running daemon picks this up within a few seconds.");
            } else {
                println!("  arugulad isn't running here: start it with `arugulad install`.");
            }
            Ok(())
        }
        Some(Command::Flags { name, switch, state_dir }) => {
            flags_cli(name.as_deref(), switch, &state_dir.unwrap_or_else(default_state_dir))
        }
        Some(Command::Telemetry { what, json, state_dir }) => {
            telemetry_cli(what, json, &state_dir.unwrap_or_else(default_state_dir))
        }
        Some(Command::Sharing { name, switch, state_dir }) => {
            sharing_cli(name, switch, &state_dir.unwrap_or_else(default_state_dir))
        }
        Some(Command::Leave { state_dir }) => {
            let dir = state_dir.unwrap_or_else(default_state_dir);
            let listen = std::fs::read_to_string(dir.join("listen")).unwrap_or_else(|_| "127.0.0.1:7681".into());
            tokio::runtime::Runtime::new()?.block_on(control::leave(&dir, listen.trim()))
        }
        // Nothing is kept across a restart on Windows yet (M58, #221).
        #[cfg(windows)]
        None => {
            heap::tune();
            tokio::runtime::Runtime::new()?.block_on(run(args.run, Default::default()))
        }
        #[cfg(unix)]
        None => {
            // Serving, a peer gone as we write (a client or hook that hung
            // up as its answer went out, a child that exited before it read
            // its stdin) is that write's EPIPE, not the daemon's end: SIGPIPE
            // is ignored again, as Rust starts. Its default (above) killed
            // the daemon outright, and every client after it found no
            // daemon. What it starts gets the default back: std's spawn
            // resets SIGPIPE in the child, and the pane shim is this binary,
            // which sets the default above.
            // SAFETY: no threads yet, and SIG_IGN is no handler.
            unsafe {
                let _ =
                    nix::sys::signal::signal(nix::sys::signal::Signal::SIGPIPE, nix::sys::signal::SigHandler::SigIgn);
            }
            heap::tune();
            // Pane terminals kept for us across a restart; taken before any
            // threads start.
            let kept = sys::take_listen_fds();
            // SAFETY: no threads yet.
            unsafe { agent::hosted::trust_system_ca(args.run.hosted) };
            tokio::runtime::Runtime::new()?.block_on(run(args.run, kept))
        }
    }
}

/// `arugulad flags`: the flags with their state, one's state, or one set.
/// It works on the state directory, not through the daemon.
fn flags_cli(name: Option<&str>, switch: Option<args::Switch>, dir: &std::path::Path) -> anyhow::Result<()> {
    use arugula_proto::flags;
    let state = |on| if on { "on" } else { "off" };
    // Where it comes from (#347): this machine, or control.
    let from = |s: flags::Source| match s {
        flags::Source::Machine => "here",
        flags::Source::Account => "account",
        flags::Source::Team => "team",
        flags::Source::Default => "default",
    };
    // The flags file may change below: keep what it said of guest ssh
    // first, as a sharing setting (native #205).
    arugula_proto::sharing::migrate(dir).map_err(|e| anyhow::anyhow!("{e}"))?;
    let Some(name) = name else {
        // Asking is what makes Developer settings show in the menus (#665).
        flags::unlock(dir).map_err(|e| anyhow::anyhow!("{e}"))?;
        let rows = flags::explain(dir);
        let width = rows.iter().map(|(f, _)| f.name.len()).max().unwrap_or(0);
        for (f, s) in rows {
            println!("{:width$}  {:3}  {:7}  {}", f.name, state(s.on), from(s.source), f.about);
        }
        return Ok(());
    };
    match switch {
        None if flags::lookup(name).is_some() => println!("{}", state(flags::get(dir, name))),
        None => match flags::retired(name) {
            Some(why) => anyhow::bail!("{why}"),
            None => anyhow::bail!("no flag named {name} (see `arugulad flags`)"),
        },
        Some(s) => {
            match s {
                args::Switch::On => flags::set(dir, name, true),
                args::Switch::Off => flags::set(dir, name, false),
                args::Switch::Unset => flags::unset(dir, name),
            }
            .map_err(|e| anyhow::anyhow!("{e}"))?;
            // An old name (aru-117) says the flag's name now.
            let name = flags::canonical(name);
            let now = flags::explain(dir).into_iter().find(|(f, _)| f.name == name).map(|(_, s)| s);
            let now = now.expect("set accepted a known flag");
            println!("{name} is {} ({})", state(now.on), from(now.source));
            if !lab_flags::BUILT {
                println!("  This build of Arugula has no Labs, so nothing changes.");
            } else if daemon_running(dir) {
                println!("  The running daemon follows at once.");
            }
        }
    }
    Ok(())
}

/// `arugulad sharing log` (Arugula #1094): who reached this machine through
/// Arugula cloud, newest first, from its own log, one line each.
fn remote_log_cli(dir: &std::path::Path) {
    use arugula_proto::sharing::REMOTE_SESSIONS_SHOWN;
    let file = dir.join(remote_log::FILE);
    let sessions = remote_log::sessions(dir, daemon_running(dir), REMOTE_SESSIONS_SHOWN);
    if sessions.is_empty() {
        println!("No one has reached this machine through Arugula cloud yet ({}).", file.display());
        return;
    }
    let who =
        |s: &arugula_proto::sharing::RemoteSession| if s.name.is_empty() { s.account.clone() } else { s.name.clone() };
    let width = sessions.iter().map(|s| who(s).chars().count()).max().unwrap_or(0);
    for s in &sessions {
        let till = match (s.open, s.closed_ms) {
            (true, _) => "open now".to_owned(),
            (false, Some(c)) => format!("for {}", lasted(c.saturating_sub(s.opened_ms) / 1000)),
            (false, None) => "until the daemon stopped".to_owned(),
        };
        let how = format!("{} by {}", s.path, s.by);
        let sign_in = remote_sign_in(s).map(|w| format!(", {w}")).unwrap_or_default();
        println!(
            "{:width$}  {:6}  {:15}  opened {}, {till}{sign_in}",
            who(s),
            s.role,
            how,
            mcp::tools::ago(s.opened_ms)
        );
    }
    if sessions.len() == REMOTE_SESSIONS_SHOWN {
        println!("The newest {REMOTE_SESSIONS_SHOWN}; every line is in {}.", file.display());
    }
}

/// The sign-in a remote session's token came from (Arugula #2312), as
/// `a CLI sign-in 0123456789abcdef`: what the account's list of sign-ins
/// shows it as, to match. None when its token didn't say.
fn remote_sign_in(s: &arugula_proto::sharing::RemoteSession) -> Option<String> {
    let kind = match s.via.as_deref() {
        Some("browser") => "a browser",
        Some("cli") => "a CLI",
        Some("app") => "the desktop app",
        Some("phone") => "the phone app",
        Some(_) => "a",
        None if s.sid.is_some() => "a",
        None => return None,
    };
    Some(match &s.sid {
        Some(sid) => format!("{kind} sign-in {sid}"),
        None => format!("{kind} sign-in"),
    })
}

/// How long something lasted, in a few characters: `40s`, `12m`, `3h`, `2d`.
fn lasted(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs}s"),
        60..3600 => format!("{}m", secs / 60),
        3600..86400 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86400),
    }
}

/// Before a join (Arugula #1194): `--remote-input` (or
/// `ARUGULA_REMOTE_INPUT`) says whether people may type into this machine
/// through Arugula cloud. Not told, nothing is asked: the join settles it,
/// off for the account's own machine as for a team's (Arugula #2320), and
/// whatever was said before stands (`sharing::joined_sets`).
fn join_remote_input(dir: &std::path::Path, given: Option<&str>) -> anyhow::Result<()> {
    if let Some(word) = given {
        arugula_proto::sharing::set_remote_input(dir, word == "on").map_err(|e| anyhow::anyhow!("{e}"))?;
        say_remote_input(dir);
    }
    Ok(())
}

/// Which way typing through Arugula cloud is here, and how to change it.
fn say_remote_input(dir: &std::path::Path) {
    if arugula_proto::sharing::remote_input(dir) {
        println!("  Typing through Arugula cloud: on, as each person's role allows (you, from your phone too).");
        println!("  Turn it off here with `arugulad sharing remote-input off`.");
    } else {
        println!("  Typing through Arugula cloud: off. Nobody types here through it, you included;");
        println!("  you can still watch from your phone and other devices. To type from them, run");
        println!("  `arugulad sharing remote-input on` here; Settings › Machines shows which way it is.");
    }
    println!();
}

/// `arugulad sharing`: the machine's sharing settings, one's state, or one
/// set (native #205). It works on the state directory, not through the
/// daemon, so only someone at the machine as its owner can.
fn sharing_cli(
    name: Option<args::SharingSetting>,
    switch: Option<args::OnOff>,
    dir: &std::path::Path,
) -> anyhow::Result<()> {
    use arugula_proto::sharing;
    let state = |on| if on { "on" } else { "off" };
    let about = "Invite a guest with only OpenSSH to a pane (`arugula share --guest`).";
    let mentions_about = "A teammate's `@<machine>` or reply in a thread reaches this machine's agents.";
    let sessions_about = "What a teammate's agent learns of this machine's sessions: `work`, `names` or `none`.";
    let remote_about = "People reaching this machine through control may type and act here; off, they only watch.";
    let feedback_about =
        "This machine's agents may send feedback to Arugula (`ARUGULA_FEEDBACK=off` turns it off too).";
    let chief_about = "Your chief of staff closes the agents its cards started, reads any pane and reruns failed checks with no card.";
    // `on`/`off` are for the switches; `work`/`names`/`none` for agent-sessions.
    let words = switch.is_some_and(|s| !matches!(s, args::OnOff::On | args::OnOff::Off));
    if words != (name == Some(args::SharingSetting::AgentSessions)) && switch.is_some() {
        anyhow::bail!("agent-sessions takes work, names or none; the others take on or off");
    }
    match (name, switch) {
        (Some(args::SharingSetting::Log), Some(_)) => anyhow::bail!("log only shows: it takes no setting"),
        (Some(args::SharingSetting::Log), None) => remote_log_cli(dir),
        (None, _) => {
            println!("guest-ssh  {:3}  {about}", state(sharing::guest_ssh(dir)));
            println!("agent-mentions  {:3}  {mentions_about}", state(sharing::agent_mentions(dir)));
            println!("agent-sessions  {:5}  {sessions_about}", sharing::agent_sessions(dir).word());
            println!("remote-input  {:3}  {remote_about}", state(sharing::remote_input(dir)));
            println!("agent-feedback  {:3}  {feedback_about}", state(sharing::agent_feedback(dir)));
            println!("chief-alone  {:3}  {chief_about}", state(sharing::chief_alone(dir)));
        }
        (Some(args::SharingSetting::ChiefAlone), None) => println!("{}", state(sharing::chief_alone(dir))),
        (Some(args::SharingSetting::ChiefAlone), Some(s)) => {
            let on = s == args::OnOff::On;
            sharing::set_chief_alone(dir, on).map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("chief-alone is {}", state(on));
            if daemon_running(dir) {
                println!("  The running daemon follows at once.");
            }
        }
        (Some(args::SharingSetting::AgentFeedback), None) => println!("{}", state(sharing::agent_feedback(dir))),
        (Some(args::SharingSetting::AgentFeedback), Some(s)) => {
            let on = s == args::OnOff::On;
            sharing::set_agent_feedback(dir, on).map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("agent-feedback is {}", state(on));
            if daemon_running(dir) {
                println!("  The running daemon follows at once.");
            }
        }
        (Some(args::SharingSetting::RemoteInput), None) => println!("{}", state(sharing::remote_input(dir))),
        (Some(args::SharingSetting::RemoteInput), Some(s)) => {
            let on = s == args::OnOff::On;
            sharing::set_remote_input(dir, on).map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("remote-input is {}", state(on));
            if daemon_running(dir) {
                println!(
                    "  The running daemon follows within seconds: open channels that could type close and come back as viewers."
                );
            }
        }
        (Some(args::SharingSetting::AgentMentions), None) => println!("{}", state(sharing::agent_mentions(dir))),
        (Some(args::SharingSetting::AgentMentions), Some(s)) => {
            let on = s == args::OnOff::On;
            sharing::set_agent_mentions(dir, on).map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("agent-mentions is {}", state(on));
            if daemon_running(dir) {
                println!("  The running daemon follows at once.");
            }
        }
        (Some(args::SharingSetting::AgentSessions), None) => println!("{}", sharing::agent_sessions(dir).word()),
        (Some(args::SharingSetting::AgentSessions), Some(s)) => {
            let what = match s {
                args::OnOff::Work => sharing::AgentListing::Work,
                args::OnOff::Names => sharing::AgentListing::Names,
                _ => sharing::AgentListing::None,
            };
            sharing::set_agent_sessions(dir, what).map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("agent-sessions is {}", what.word());
            if daemon_running(dir) {
                println!("  The running daemon follows at once.");
            }
        }
        (Some(args::SharingSetting::GuestSsh), None) => println!("{}", state(sharing::guest_ssh(dir))),
        (Some(args::SharingSetting::GuestSsh), Some(s)) => {
            let on = s == args::OnOff::On;
            sharing::set_guest_ssh(dir, on).map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("guest-ssh is {}", state(on));
            if !lab_flags::BUILT {
                println!("  This build of Arugula has no guest ssh, so nothing changes.");
            } else if daemon_running(dir) {
                println!("  The running daemon follows at once.");
            }
            if lab_flags::BUILT && !on {
                println!("  Every ssh invite has ended, and anyone using one is cut off.");
            }
        }
    }
    Ok(())
}

/// `arugulad telemetry`: the owner's answer, or what is sent. It works on
/// the state directory, not through the daemon.
fn telemetry_cli(what: args::TelemetryCmd, json: bool, dir: &std::path::Path) -> anyhow::Result<()> {
    use arugula_proto::telemetry as consent;
    match what {
        args::TelemetryCmd::On | args::TelemetryCmd::Off => {
            let on = what == args::TelemetryCmd::On;
            consent::set(dir, on, "cli", arugula_e2e::now_ms()).map_err(|e| anyhow::anyhow!("{e}"))?;
            let state = consent::enabled(dir);
            println!("Telemetry is {}", state.why.line());
            if on && !state.on {
                println!("  Nothing is sent while that holds.");
            } else if on {
                println!("  See what is sent with `arugulad telemetry status`.");
            } else {
                println!("  The install id and anything not yet sent are deleted.");
            }
            if daemon_running(dir) {
                println!("  The running daemon follows within a minute.");
            }
        }
        args::TelemetryCmd::Status => {
            let t = telemetry::Telemetry::from_env(dir, &home());
            t.set_signer(Arc::new(telemetry::FromFile(control::joined_in(dir))));
            let info = t.info();
            if json {
                println!("{}", serde_json::to_string_pretty(&info)?);
                return Ok(());
            }
            println!("Telemetry is {}", info.why.line());
            if let Some(install) = &info.install {
                println!("  install  {install}");
            }
            println!("  sent to  {} ({})", info.url, if info.signed { "signed as this machine" } else { "unsigned" });
            if let Some(p) = &info.preview {
                let head = if info.on {
                    "The next report, as it would be sent:"
                } else {
                    "Nothing is sent. With `arugulad telemetry on`, the first report would be (docs/telemetry.md):"
                };
                println!("\n{head}\n{}", serde_json::to_string_pretty(p)?);
            }
        }
    }
    Ok(())
}

/// The block types this build makes. A type with no entry here is refused
/// when someone opens one (`BlockKinds::create` says why).
fn kinds(
    mcp: Option<mcp::Link>,
    secrets: block::Secrets,
    rules: std::sync::Arc<rules::Rules>,
    invite: &invite::Hook,
) -> block::BlockKinds {
    use arugula_proto::BlockType;
    use block::Make;
    let mut kinds = block::BlockKinds::default();
    kinds.add(BlockType::Browser, Make(browser::Browser::create));
    editors::kinds(&mut kinds);
    forges::kinds(&mut kinds);
    kinds.add(BlockType::TeamChat, Make(team_chat::TeamChat::create));
    kinds.typed::<board_block::BoardBlock>();
    kinds.typed::<embed_block::EmbedBlock>();
    lab_hooks::labs().kinds(&mut kinds, invite);
    // The feature crates' (#232): the agent and chat blocks, Docs, invites.
    let cx = features::KindsCx { invite: invite.clone(), mcp, secrets, rules };
    features::kinds(&mut kinds, &cx);
    kinds
}

/// What VM panes get their machines from: loam, when `--loam-url` names
/// it. Without it there is no provider, and VM panes are off.
struct ProviderArgs<'a> {
    loam_url: Option<&'a str>,
    loam_key_file: &'a std::path::Path,
}

/// The sandbox provider VM panes run on: `Some` when one is set up here
/// (`--loam-url`, with its key on disk), behind the `sandbox-providers`
/// flag ([`provider_gate::Gated`], #489): the adapter is opened only with
/// the flag on, on the running daemon, and with it off nothing is read or
/// asked of a provider.
fn open_provider(
    labs: &'static dyn lab_hooks::Hooks,
    state_dir: &std::path::Path,
    a: ProviderArgs<'_>,
) -> Option<std::sync::Arc<dyn provider::Provider>> {
    let url = a.loam_url?;
    // A build without Labs: its hook says so.
    if !lab_flags::BUILT {
        return labs.open_loam(url, a.loam_key_file);
    }
    if !std::fs::metadata(a.loam_key_file).is_ok_and(|m| m.len() > 0) {
        warn!(file = %a.loam_key_file.display(), "no loam key; VM panes are off");
        return None;
    }
    let (url, key) = (url.to_owned(), a.loam_key_file.to_owned());
    let open: provider_gate::Open = Box::new(move || labs.open_loam(&url, &key));
    Some(std::sync::Arc::new(provider_gate::Gated::new(state_dir, "loam", open)))
}

/// Where the token for the Sprites adapter (wisp) was, before the adapter
/// was removed with the older machine model. It is left where it is and
/// never read (and `fs` still never serves it); the log says so once, so
/// a machine that was set up for wisp knows why its VM panes are off.
fn old_wisp_token() -> PathBuf {
    let token = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"))
        .join("wisp/token");
    if token.exists() {
        warn!(
            file = %token.display(),
            "a wisp token is here, but the Sprites adapter was removed: loam is the only sandbox provider (--loam-url and its key); VM panes made on wisp can't be reached"
        );
    }
    token
}

async fn run(mut args: RunArgs, mut kept: std::collections::HashMap<String, pane::Kept>) -> anyhow::Result<()> {
    // Bound first: a port that's taken fails at once, and port 0 is known
    // before anything uses it (#66).
    let listener = tokio::net::TcpListener::bind(args.listen)
        .await
        .map_err(|e| anyhow::anyhow!("can't listen on {}: {e}", args.listen))?;
    args.listen = listener.local_addr()?;
    if args.hosted {
        hosted::headless(&mut args);
        // A box from a workspace's snapshot (M263): nothing of the
        // builder's daemon is kept, before anything here reads its state.
        let state_dir = args.state_dir.clone().unwrap_or_else(default_state_dir);
        hosted::first_boot(&state_dir);
    }
    let mut public_hosts = args.public_hosts.clone();
    let mut owner = args.owner.clone();
    // A hosted box has no tailnet (M180).
    let local_api = if args.hosted { None } else { tailscale::LocalApi::find(args.tailscale_socket.as_deref()) };
    let status = match &local_api {
        Some(api) => api
            .settled_status(std::time::Duration::from_secs(30))
            .await
            .map_err(|e| info!(error = %e, "no tailnet"))
            .ok(),
        None => None,
    };
    let mut direct_urls = args.direct_urls.clone();
    for u in &mut direct_urls {
        let mut host = reqwest::Url::parse(u).map_err(|e| anyhow::anyhow!("--direct-url {u}: {e}"))?;
        // Port 0: the one --listen got (#67).
        if host.port() == Some(0) {
            let _ = host.set_port(Some(args.listen.port()));
            *u = host.as_str().trim_end_matches('/').to_owned();
        }
        let host = match (host.host_str(), host.port()) {
            (Some(h), Some(p)) => format!("{h}:{p}"),
            (Some(h), None) => h.to_owned(),
            _ => anyhow::bail!("--direct-url {u} has no host"),
        };
        public_hosts.push(host);
    }
    if let Some(t) = &status {
        info!(host = %t.host, userspace = t.userspace, "accepting tailnet host");
        public_hosts.push(t.host.clone());
        direct_urls.push(format!("https://{}", t.host));
        owner = owner.or(t.login.clone());
    }
    info!(owner = owner.as_deref().unwrap_or("<none: tailnet requests refused>"), "tailnet owner");
    let owner_login = owner.clone();
    // Reachable without serve, on our own port: when not bound to loopback
    // (at the listen address, or bound to every address, at this node's
    // tailnet ones), or when tailscaled's netstack forwards the port to us.
    let userspace = status.as_ref().is_some_and(|t| t.userspace);
    let everywhere = args.listen.ip().is_unspecified();
    let mut direct: Vec<String> = access::direct_address(args.listen).into_iter().collect();
    if everywhere || userspace {
        direct.extend(status.iter().flat_map(|t| &t.ips).map(|ip| access::host_name(*ip)));
    }
    if !direct.is_empty() || everywhere || userspace {
        direct.extend(public_hosts.iter().cloned());
    }
    let mut access =
        access::Access::new(args.listen.port(), &public_hosts, &direct, &args.allow_origins, owner.clone());
    if let Some(t) = &status {
        access = access.with_tailnet_name(&t.host);
    }
    // Loopback is everyone's on this machine: callers there show the local
    // token.
    let state_dir = args.state_dir.clone().unwrap_or_else(default_state_dir);
    let local_token_file = localauth::path(&state_dir);
    {
        let file = &local_token_file;
        let existed = file.exists();
        let token = localauth::load_or_create(file)
            .map_err(|e| anyhow::anyhow!("the local token ({}): {e:#}", file.display()))?;
        access = access
            .require_local_token(&token, args.listen)
            .with_legacy_cookie_until(localauth::legacy_until(&state_dir, existed));
        info!(file = %file.display(), "loopback callers need the local token; `arugula web` opens the page signed in");
    }
    let identify = tailscale::Identify::new(local_api, userspace);
    let name = args.name.clone().unwrap_or_else(|| {
        status
            .as_ref()
            .and_then(|t| t.host.split('.').next().map(str::to_owned))
            .or_else(hostname)
            .unwrap_or_else(|| "arugula".into())
    });
    info!(name, "this host");

    let (shell, shell_args) = match &args.shell {
        Some(cmd) => {
            let mut words = cmd.split_whitespace().map(String::from);
            let program = words.next().ok_or_else(|| anyhow::anyhow!("--shell is empty"))?;
            (program, words.collect())
        }
        None => {
            let shell = login_shell();
            let args = login_args(&shell);
            (shell, args)
        }
    };
    let state_dir = args.state_dir.clone().unwrap_or_else(default_state_dir);
    let store = store::StateDir::open(state_dir.clone())?;
    info!(state = %state_dir.display(), "state directory");
    if let Err(e) = store::write_atomic(&state_dir.join("listen"), args.listen.to_string().as_bytes()) {
        warn!(error = %e, "can't record the listen address");
    }
    start_sites(&args.blocks, &access, owner, args.listen, &state_dir)?;
    #[cfg_attr(unix, allow(unused_mut))]
    let mut launch = pane::Launcher::detect(args.keep_panes);
    // Windows: pane hosts run from a copy of this exe (M58).
    #[cfg(windows)]
    {
        launch.host = host::exe(&state_dir);
    }
    #[cfg(unix)]
    if launch.hold {
        // Terminals the last daemon's pane shims kept, adopted like the FD
        // store's.
        kept.extend(holder::collect(&state_dir));
    }
    // Windows: panes whose hosts outlived the last daemon (M58).
    #[cfg(windows)]
    kept.extend(host::collect(&state_dir));
    info!(scopes = launch.scopes, fd_store = launch.fd_store, hold = launch.hold, kept = kept.len(), "pane launcher");
    // What the feature crates keep moves before the layout is restored and
    // before closed folders are pruned (the Docs of the old layout into the
    // library: the blocks' configs name their Doc).
    features::prepare(&state_dir);
    store.prune_closed(store::CLOSED_RETENTION_MS);
    let integration = if args.no_shell_integration {
        None
    } else {
        match shellint::Integration::install(state_dir.join("shell")) {
            Ok(i) => Some(i),
            Err(e) => {
                tracing::warn!(error = %e, "can't install shell integration; panes run without it");
                None
            }
        }
    };
    let socket = socket_path(&state_dir)?;
    editors::install(editors::Settings {
        dir: state_dir.join("editor"),
        // Beside the CLI's socket, which is kept short enough.
        socket: PathBuf::from(format!("{}-code", socket.display())),
        binary: args.editors.code_server.clone(),
        cache: std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".cache"))
            .join("arugula/code-server"),
        releases: args.editors.code_server_releases.clone(),
        idle: args.editors.editor_idle,
        // Long enough to ride out a daemon restart, short enough that a
        // closed block's extension host goes.
        grace: 300,
        launch: launch.clone(),
    });
    update::start(update::Settings {
        state_dir: state_dir.clone(),
        url: args.update_url.clone(),
        enabled: !args.no_update_check,
    });
    let push = match push::Push::open(state_dir.join("push")) {
        Ok(p) => Some(p),
        Err(e) => {
            tracing::warn!(error = %e, "web push is off");
            None
        }
    };
    // loam, when it's named: the only sandbox provider.
    let loam_key_file = args.loam_key_file.clone().unwrap_or_else(|| {
        arugula_proto::dirs::config_dir().unwrap_or_else(|| home().join(".config/arugula")).join("loam-key")
    });
    let provider = open_provider(
        lab_hooks::labs(),
        &state_dir,
        ProviderArgs { loam_url: args.loam_url.as_deref().filter(|u| !u.is_empty()), loam_key_file: &loam_key_file },
    );
    let old_wisp_token = old_wisp_token();
    let config = arugula_proto::dirs::config_dir().unwrap_or_else(|| home().join(".config/arugula"));
    let secrets = {
        block::Secrets {
            anthropic_key: args.anthropic_key_file.clone().unwrap_or_else(|| config.join("anthropic-key")),
            claude_token: args.claude_token_file.clone().unwrap_or_else(|| config.join("claude-oauth-token")),
        }
    };
    // Studio apps (M35): the token that lists them and mints ways in.
    let studio_file = args.studio_file.clone().unwrap_or_else(|| state_dir.join("studio.json"));
    lab_hooks::labs().install_studio(studio_file.clone(), args.studio_file.is_some());
    // What `fs` never serves, besides the state directory and people's
    // logins (`fs::CREDENTIALS`): the config directory (the CLI's login,
    // agents' keys) under either name (both stay where one couldn't be
    // moved), the logins `$XDG_CONFIG_HOME` moves out of `~/.config`, and
    // the secrets kept elsewhere.
    let config_home = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut private = config_home.as_deref().map(arugula_mux::fs::credentials_in_config_home).unwrap_or_default();
    private.extend([
        config.with_file_name(arugula_proto::rename::OLD),
        config,
        old_wisp_token,
        loam_key_file,
        secrets.anthropic_key.clone(),
        secrets.claude_token.clone(),
        studio_file.clone(),
        local_token_file,
    ]);
    let acl = std::sync::Arc::new(acl::Acl::open(&state_dir));
    let mcp_tokens = mcp::Tokens::open(&state_dir);
    // Agent blocks reach MCP on loopback (M16).
    let mcp_link = Some({
        let ip = match args.listen.ip() {
            std::net::IpAddr::V4(v4) if v4.is_unspecified() => std::net::Ipv4Addr::LOCALHOST.into(),
            std::net::IpAddr::V6(v6) if v6.is_unspecified() => std::net::Ipv6Addr::LOCALHOST.into(),
            ip => ip,
        };
        let cli = std::env::current_exe()
            .map(|e| e.with_file_name(format!("arugula{}", std::env::consts::EXE_SUFFIX)))
            .ok()
            .filter(|c| c.exists());
        mcp::Link {
            url: format!("http://{}/mcp", SocketAddr::new(ip, args.listen.port())),
            cli: cli.unwrap_or_else(|| "arugula".into()),
            socket: socket.clone(),
            tokens: mcp_tokens.clone(),
            serve: Default::default(),
        }
    });
    let mcp_serve = mcp_link.as_ref().map(|l| l.serve.clone());
    let control = control::Control::new(
        &state_dir,
        direct_urls.clone(),
        args.control_url.trim_end_matches('/').to_owned(),
        acl.clone(),
        args.no_relay,
    );
    // M185: a hosted box's agent turns ask the platform whose key pays.
    // First: the feature crates ask whether this is a hosted box.
    agent::hosted::init(control.clone(), args.hosted);
    // The feature crates' use of control (Doc blocks share through it, #1066).
    features::with_control(&control);
    // M40: forge blocks' live updates (control's GitHub App, hooks here).
    forges::start(state_dir.clone(), Some(&control), direct_urls.clone());
    // Claude Code's IDE (M28): its relay keeps the connections.
    let ide =
        editors::start_ide(args.no_claude_ide, args.claude_ide_dir.clone(), &state_dir, &home(), launch.clone()).await;
    let invite_hook = invite::Hook::default();
    let rules = rules::Rules::open(store.root().join("rules.json"));
    let kinds = std::sync::Arc::new(kinds(mcp_link.clone(), secrets.clone(), rules.clone(), &invite_hook));
    #[cfg(unix)]
    let pane_gone: Arc<dyn mux::PaneGone> = Arc::new(upload::Uploads);
    #[cfg(not(unix))]
    let pane_gone: Arc<dyn mux::PaneGone> = Arc::new(NoUploads);
    let (turns_tx, turns_rx) = tokio::sync::mpsc::unbounded_channel();
    let (failed_tx, failed_rx) = tokio::sync::mpsc::unbounded_channel();
    let config = mux::Config {
        acl: acl.clone(),
        notify: Arc::new(push::Notifier { push: push.clone(), control: control.clone() }),
        people: control.clone(),
        owner_name: owner_login.clone().unwrap_or_else(|| "owner".into()),
        owner_pic: None,
        guest_machines: args.guest_machines,
        shell,
        shell_args,
        home: home(),
        manager_env: !args.no_manager_env,
        launch,
        integration,
        socket: socket.clone(),
        provider: provider.clone(),
        daemon_id: daemon_id(&store),
        private,
        kinds,
        pane_env: editors::pane_env(&ide),
        shell_env_skip: vec!["CLAUDE_CODE_SSE_PORT".into()],
        sessions: agent::sessions(),
        pane_gone,
        usage: Arc::new(telemetry::Hooks),
        followups: Arc::new(agent_mentions::TurnReports(turns_tx.clone(), failed_tx)),
        at_exit: Some(mux::AtExit(Arc::new(|| lab_hooks::labs().at_exit()))),
    };
    // M101: counting starts with the mux; reports, once control is known.
    let telemetry = telemetry::Telemetry::from_env(&state_dir, &home());
    telemetry.start(control.clone());
    // #1216: feedback queued while control was away goes when it can.
    feedback::start(&state_dir, control.clone());
    let mux = mux::start(config, store, kept, editors::pane_cards(&ide));
    editors::run_ide(&ide, mux.clone());
    editors::watch_panes(mux.clone());

    let hosts = hosts::Hosts::open(&state_dir, name.clone());
    hosts.spawn_probe();
    let shares = share::Shares::open(&state_dir);
    // Guest SSH access was the `guest-ssh` flag: a machine that had it on
    // keeps it on (native #205).
    if let Err(e) = arugula_proto::sharing::migrate(&state_dir) {
        warn!(error = %e, "couldn't keep the guest-ssh flag as Guest SSH access");
    }
    // Sessions the daemon before this one left open ended with it (#1094).
    remote_log::started(&state_dir);
    let guest_listen = match args.guest_ssh.as_str() {
        "off" => None,
        a => Some(a.parse::<SocketAddr>().map_err(|e| anyhow::anyhow!("--guest-ssh {a}: {e}"))?),
    };
    let guest_given =
        !["off", lab_hooks::GUEST_SSH_LISTEN].contains(&args.guest_ssh.as_str()) || args.guest_ssh_host.is_some();
    // Synced history (M4c, removed in 0.67) left sealed files nothing reads
    // now; they're the owner's to delete, so say so rather than touch them.
    let synced_dir = state_dir.join("synced");
    if synced_dir.is_dir() {
        warn!(
            dir = %synced_dir.display(),
            "holds history other hosts synced here, sealed; syncing was removed and nothing reads it now: delete the directory when you're done with it (`rm -r`)"
        );
    }
    // Labs' guest invites.
    lab_hooks::labs().open(lab_hooks::Start {
        state_dir: state_dir.clone(),
        guest_listen,
        guest_host: args.guest_ssh_host.clone(),
        guest_given,
    });
    let app = server::App::new(
        access,
        identify,
        mux.clone(),
        push,
        ide,
        hosts,
        shares,
        control.clone(),
        acl.clone(),
        mcp_tokens,
        hand::Hands::open(&state_dir),
        rules,
    );
    // Control hears where the turns that took teammates' mentions are (#540),
    // and of the ones a wake couldn't send (#1339).
    app.agent_mentions.wakes.report_to(turns_tx);
    crate::task::spawn(agent_mentions::keep_telling(app.clone(), turns_rx));
    // A turn that took a room's post and failed says so there (Arugula #1822).
    crate::task::spawn(turn_failures::keep_posting(app.clone(), failed_rx));
    // The watches it holds itself, on its own panes and blocks.
    crate::task::spawn(local_watches::keep(app.clone()));
    // A conversation's watches end with it (Arugula #1925).
    crate::task::spawn(watch_owners::keep(app.clone()));
    // Its schedules, on a clock (Arugula #1768).
    crate::task::spawn(schedules::keep(app.clone()));
    // What the inbox still holds from before a restart is a card again (#551).
    let reraised = app.clone();
    crate::task::spawn(async move { agent_mentions::reraise(&reraised).await });
    // Labs' guest ssh server, and (M78) tasks for this machine's agents
    // that a restart interrupted.
    lab_hooks::labs().start(&app);
    // Daemon-side Managoat was removed: an old service file's flag still
    // parses, and says so.
    if args.managoat_account_stream {
        tracing::warn!(
            "--managoat-account-stream does nothing: daemon-side Managoat was removed (cloud agents run through Arugula cloud)"
        );
    }
    // A hosted box looks for a newer daemon before the relay first dials
    // (Arugula #1284).
    let first_dial = args.hosted.then(|| control.hold_dial());
    control.start(app.clone());
    acting::start(control.clone());
    session_project::start(app.clone());
    session_holds::start(app.clone());
    guided_clips::start(control.clone());
    if let Some(first_dial) = first_dial {
        hosted::start(&app, state_dir.clone(), args.control_url.clone(), first_dial);
    }
    if let Some(serve) = mcp_serve
        && let Some(pipe) = mcp::pipe_server(&app)
    {
        let _ = serve.set(pipe);
    }
    let _ = invite_hook.set(std::sync::Arc::downgrade(&app));
    // Read-only links end on time (M19). A closed session's go with it in
    // the mux, which can't reach control: control hears what's left here.
    {
        let (acl, mux, control) = (acl.clone(), mux.clone(), control.clone());
        crate::task::spawn(async move {
            let mut told = acl.links_until();
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                let pruned = acl.prune_links();
                if pruned {
                    mux.send(mux::Cmd::AclChanged);
                }
                let until = acl.links_until();
                if pruned || until != told {
                    control.poke();
                }
                told = until;
            }
        });
    }
    start_background(&app);
    // TCP_NODELAY on every accepted connection (axum leaves Nagle on).
    // The relay's mux (`relay_ws.rs`) writes a DATA frame and a GRANT back
    // to back, and with Nagle the second waits for the peer's delayed ACK:
    // 40 ms on every relayed keystroke (found in S15, on the dial-out
    // tunnel that first carried it).
    let listener = listener.tap_io(|tcp| {
        let _ = tcp.set_nodelay(true);
    });
    info!(addr = %args.listen, "listening");
    // Listened for before anything answers (#2034): a SIGTERM once the
    // socket answers saves, even before the last select first polls.
    let signalled = signalled()?;
    #[cfg(unix)]
    {
        // The CLI's socket: replace a stale one from a previous run.
        let _ = std::fs::remove_file(&socket);
        let local = tokio::net::UnixListener::bind(&socket)?;
        {
            // Owner only, wherever it is (its directory is private too).
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
        }
        crate::task::spawn(axum::serve(local, server::local_router(app.clone())).into_future());
        // Editors in dev containers join here (M28): a directory of its own.
        if editors::joinable() {
            match editors_socket(&state_dir) {
                Ok(l) => {
                    crate::task::spawn(axum::serve(l, server::editors_router(app.clone())).into_future());
                }
                Err(e) => warn!(error = %e, "no socket for editors in containers"),
            }
        }
    }
    // Windows: a named pipe this user alone can open. Another daemon on
    // the same state directory has it already: say so rather than share.
    #[cfg(windows)]
    {
        let local = pipe::PipeListener::bind(&socket.display().to_string())
            .map_err(|e| anyhow::anyhow!("can't serve {} (another arugulad here?): {e}", socket.display()))?;
        crate::task::spawn(axum::serve(local, server::local_router(app.clone())).into_future());
    }
    info!(socket = %socket.display(), "listening");
    // In a debug build, `ARUGULA_SERVE_PAUSE_MS` holds it here, answering
    // on its socket before the select below (for tests: a stop then, #2034).
    if cfg!(debug_assertions)
        && let Some(ms) = std::env::var("ARUGULA_SERVE_PAUSE_MS").ok().and_then(|v| v.parse::<u64>().ok())
    {
        tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
    }
    sys::notify("READY=1");
    tokio::select! {
        r = axum::serve(listener, server::router(app).into_make_service_with_connect_info::<SocketAddr>()) => r?,
        _ = signalled => {
            sys::notify("STOPPING=1");
            info!("shutting down: saving every pane");
            mux.shutdown().await;
            telemetry.save();
        }
    }
    // Returning drops open connections; panes' shells are hung up as their
    // terminals close, after everything is saved.
    Ok(())
}

/// `POST /api/daemon/stop` (on the local socket): stop as on a signal.
static STOP: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Windows: Ctrl-C, the console closing, logoff or shutdown. Listened
/// for from the call; the future waits for one.
#[cfg(windows)]
fn signalled() -> std::io::Result<impl std::future::Future<Output = ()>> {
    use tokio::signal::windows;
    let (mut c, mut close, mut shutdown, mut logoff) =
        (windows::ctrl_c()?, windows::ctrl_close()?, windows::ctrl_shutdown()?, windows::ctrl_logoff()?);
    Ok(async move {
        tokio::select! {
            _ = c.recv() => {}
            _ = STOP.notified() => {}
            _ = close.recv() => {}
            _ = shutdown.recv() => {}
            _ = logoff.recv() => {}
        }
    })
}

/// SIGTERM or SIGINT, handled from the call (their default kills the
/// daemon unsaved); the future waits for one.
#[cfg(unix)]
fn signalled() -> std::io::Result<impl std::future::Future<Output = ()>> {
    use tokio::signal::unix::{SignalKind, signal};
    let (mut term, mut int) = (signal(SignalKind::terminate())?, signal(SignalKind::interrupt())?);
    Ok(async move {
        tokio::select! {
            _ = int.recv() => {}
            _ = STOP.notified() => {}
            _ = term.recv() => {}
        }
    })
}

/// Checks of the whole daemon, with every feature crate registered: the
/// binary's tests run them (`crates/arugulad/src/whole_tests.rs`), with the
/// cargo feature `whole-tests` (#232).
#[cfg(feature = "whole-tests")]
#[doc(hidden)]
pub mod whole {
    use arugula_proto::BlockType;

    /// Every type that was made when `block::create` was a `match` has an
    /// entry in the table, in a build with Labs and in one without; the
    /// two that never were (`Terminal`, `Unknown`) still have none, nor
    /// does `Remote`, a word kept only so a stored layout parses.
    pub fn every_type_the_daemon_makes_has_a_kind() {
        let kinds = super::kinds(
            None,
            Default::default(),
            crate::rules::Rules::open(std::env::temp_dir().join("arugula-kinds-test-rules.json")),
            &Default::default(),
        );
        let all = [
            BlockType::Terminal,
            BlockType::Browser,
            BlockType::Agent,
            BlockType::Editor,
            BlockType::Diff,
            BlockType::File,
            BlockType::Remote,
            BlockType::Workspace,
            BlockType::App,
            BlockType::Forge,
            BlockType::Invite,
            BlockType::Agents,
            BlockType::Doc,
            BlockType::Chat,
            BlockType::TeamChat,
            BlockType::Board,
            BlockType::Embed,
            BlockType::Unknown,
        ];
        // A new type is a compile error here until it is listed above.
        for kind in all {
            match kind {
                BlockType::Terminal
                | BlockType::Browser
                | BlockType::Agent
                | BlockType::Editor
                | BlockType::Diff
                | BlockType::File
                | BlockType::Remote
                | BlockType::Workspace
                | BlockType::App
                | BlockType::Forge
                | BlockType::Invite
                | BlockType::Agents
                | BlockType::Doc
                | BlockType::Chat
                | BlockType::TeamChat
                | BlockType::Board
                | BlockType::Embed
                | BlockType::Unknown => {}
            }
            let made = !matches!(kind, BlockType::Terminal | BlockType::Unknown | BlockType::Remote);
            assert_eq!(kinds.has(kind), made, "{kind:?}");
        }
    }
}

#[cfg(all(test, feature = "labs"))]
mod provider_tests {
    use super::*;
    use arugula_mux::provider::{Begin, Caps, Conn, Exec, ExecSink, Pipe, PipeBegin, Provider, Sandbox, ServiceDef};
    use futures_util::future::BoxFuture;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// An adapter that lists one sandbox and says when it's dropped.
    struct Fake(Arc<AtomicBool>);

    impl Drop for Fake {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    impl std::fmt::Debug for Fake {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Fake")
        }
    }

    fn no<'a, T: Send + 'a>() -> BoxFuture<'a, anyhow::Result<T>> {
        Box::pin(async { Err(anyhow::anyhow!("not here")) })
    }

    impl Provider for Fake {
        fn name(&self) -> &str {
            "fake"
        }
        fn caps(&self) -> &Caps {
            static CAPS: std::sync::OnceLock<Caps> = std::sync::OnceLock::new();
            CAPS.get_or_init(|| Caps {
                exec_replay: 7,
                exec_offset: true,
                reattach_owner: true,
                reattach_resize: true,
                kill_signal: true,
                kill_grace_ms: 1,
                cold: arugula_mux::provider::Cold::Restore,
                fs: true,
                fs_browse: true,
                services: true,
            })
        }
        fn list<'a>(&'a self, prefix: &'a str) -> BoxFuture<'a, anyhow::Result<Vec<Sandbox>>> {
            Box::pin(async move { Ok(vec![Sandbox { name: format!("{prefix}1"), status: "running".into() }]) })
        }
        fn status<'a>(&'a self, _: &'a str) -> BoxFuture<'a, anyhow::Result<Option<Sandbox>>> {
            no()
        }
        fn create<'a>(&'a self, _: &'a str, _: Option<&'a str>) -> BoxFuture<'a, anyhow::Result<()>> {
            no()
        }
        fn delete<'a>(&'a self, _: &'a str) -> BoxFuture<'a, anyhow::Result<()>> {
            no()
        }
        fn wake<'a>(&'a self, _: &'a str) -> BoxFuture<'a, anyhow::Result<()>> {
            no()
        }
        fn dial<'a>(&'a self, _: &'a str, _: u16) -> BoxFuture<'a, std::io::Result<Conn>> {
            Box::pin(async { Err(std::io::Error::other("not here")) })
        }
        fn exec_tty(
            self: Arc<Self>,
            _: &tokio::runtime::Handle,
            _: String,
            _: Begin,
            _: (u16, u16),
            _: ExecSink,
        ) -> Exec {
            Exec { tx: tokio::sync::mpsc::unbounded_channel().0 }
        }
        fn kill<'a>(&'a self, _: &'a str, _: &'a str, _: &'a str) -> BoxFuture<'a, anyhow::Result<()>> {
            no()
        }
        fn run<'a>(&'a self, _: &'a str, _: &'a [&'a str]) -> BoxFuture<'a, anyhow::Result<(Vec<u8>, Option<i32>)>> {
            no()
        }
        fn pipe<'a>(&'a self, _: &'a str, _: PipeBegin) -> BoxFuture<'a, anyhow::Result<Pipe>> {
            no()
        }
        fn write_file<'a>(&'a self, _: &'a str, _: &'a str, _: Vec<u8>, _: u32) -> BoxFuture<'a, anyhow::Result<()>> {
            no()
        }
        fn put_service<'a>(&'a self, _: &'a str, _: &'a str, _: &'a ServiceDef) -> BoxFuture<'a, anyhow::Result<()>> {
            no()
        }
        fn delete_service<'a>(&'a self, _: &'a str, _: &'a str) -> BoxFuture<'a, anyhow::Result<()>> {
            no()
        }
    }

    /// Labs that counts how often the adapter was opened, and says when
    /// the last one it opened was dropped.
    #[derive(Default)]
    struct Asked {
        loam: AtomicUsize,
        dropped: Arc<AtomicBool>,
    }

    impl Asked {
        fn opened(&self) -> usize {
            self.loam.load(Ordering::SeqCst)
        }
    }

    impl lab_hooks::Hooks for Asked {
        fn open_loam(&self, _: &str, _: &std::path::Path) -> Option<Arc<dyn Provider>> {
            self.loam.fetch_add(1, Ordering::SeqCst);
            self.dropped.store(false, Ordering::SeqCst);
            Some(Arc::new(Fake(self.dropped.clone())))
        }
    }

    /// The gate ([`provider_gate::Gated`]) over a fake adapter: this is
    /// what covers the provider trait's wrapper, since no test drives a
    /// real provider; the loam adapter itself is tested against a fake
    /// loam in its own crate.
    #[tokio::test]
    async fn the_provider_follows_the_flag_on_the_running_daemon() {
        use arugula_mux::provider::{Begin, ExecEvent};
        use arugula_proto::flags::{SANDBOX_PROVIDERS, set};
        let dir = std::env::temp_dir().join(format!("arugula-provider-gate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let key = dir.join("loam-key");
        let labs: &'static Asked = Box::leak(Box::default());
        let args = |loam: Option<&'static str>| ProviderArgs { loam_url: loam, loam_key_file: &key };

        // No `--loam-url`, or no key: not set up, whatever the flag says.
        std::fs::write(&key, "loam_k").unwrap();
        assert!(open_provider(labs, &dir, args(None)).is_none(), "no --loam-url");
        std::fs::write(&key, "").unwrap();
        assert!(open_provider(labs, &dir, args(Some("https://loam.example"))).is_none(), "an empty key");
        std::fs::remove_file(&key).unwrap();
        assert!(open_provider(labs, &dir, args(Some("https://loam.example"))).is_none(), "no key file");
        std::fs::write(&key, "loam_k").unwrap();
        assert_eq!(labs.opened(), 0);

        // Off (the default): set up, so `vms` can say so, but nothing opens
        // and every call is the flag's refusal.
        let p = open_provider(labs, &dir, args(Some("https://loam.example"))).expect("a key file: set up");
        assert_eq!(p.name(), "loam");
        let e = p.list("arugula-eph-").await.unwrap_err().to_string();
        assert!(e.contains("arugulad flags sandbox-providers on"), "{e}");
        assert!(!p.caps().fs_browse);
        assert_eq!(labs.opened(), 0);
        // A terminal asked for with the flag off is lost at once, with the
        // refusal as its output.
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let spawn =
            arugula_mux::pane::Spawn { program: "bash".into(), args: vec![], cwd: Default::default(), env: vec![] };
        let begin = Begin::New { spawn, image: None, create: true };
        let _exec = p.clone().exec_tty(
            &tokio::runtime::Handle::current(),
            "m1".into(),
            begin,
            (80, 24),
            Box::new(move |e| tx.send(e).is_ok()),
        );
        match rx.recv().await.unwrap() {
            ExecEvent::Output(o) => assert!(String::from_utf8_lossy(&o).contains("sandbox-providers"), "{o:?}"),
            e => panic!("{e:?}"),
        }
        assert!(matches!(rx.recv().await.unwrap(), ExecEvent::Lost { machine_gone: false }));
        assert_eq!(labs.opened(), 0);

        // On: the next call opens it, no restart.
        set(&dir, SANDBOX_PROVIDERS, true).unwrap();
        assert_eq!(p.list("m").await.unwrap()[0].name, "m1");
        assert!(p.caps().fs_browse, "the adapter's capabilities");
        assert_eq!(labs.opened(), 1);
        assert_eq!(p.list("m").await.unwrap().len(), 1, "opened once");
        assert_eq!(labs.opened(), 1);

        // Off again, by its old name: refused, and the adapter is dropped.
        set(&dir, "vms", false).unwrap();
        assert!(p.list("m").await.is_err());
        assert!(labs.dropped.load(Ordering::SeqCst), "the adapter is let go of");
        assert!(p.status("m1").await.is_err());
        assert_eq!(labs.opened(), 1);

        // And on again: a new one.
        set(&dir, SANDBOX_PROVIDERS, true).unwrap();
        assert!(p.status("m1").await.is_err(), "the fake has no status");
        assert_eq!(labs.opened(), 2);

        // With the flag on now, opened at once.
        let p = open_provider(labs, &dir, args(Some("https://loam.example"))).expect("a key file: set up");
        assert_eq!((p.name(), labs.opened()), ("loam", 3));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
