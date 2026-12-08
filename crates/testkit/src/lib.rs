//! The harness for arugulad's integration tests (#200): a dev daemon with
//! a state dir and socket of its own, the requests tests make to it, waits,
//! and cleanup when it's dropped. `docs/testing.md` has how to use it.
//!
//! ```ignore
//! let d = arugula_testkit::arugulad!("api").env("PS1", "$ ").start();
//! let pane = d.post("/api/run", json!({"command": "exit 4"}))["pane"].as_u64().unwrap();
//! assert_eq!(d.get(&format!("/api/panes/{pane}/wait?until=exit&timeout=10"))["code"], 4);
//! ```

pub mod fixture;
pub mod listen;
pub mod schema;
pub mod strays;

use std::{
    ffi::{OsStr, OsString},
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

#[cfg(unix)]
use nix::{sys::signal::Signal, unistd::Pid};
use serde_json::Value;

/// A [`Builder`] for the calling package's `arugulad`
/// (`CARGO_BIN_EXE_arugulad`, so only the daemon's own tests can use it),
/// with its state dir named after `tag`.
#[macro_export]
macro_rules! arugulad {
    ($tag:expr) => {
        $crate::Builder::new(env!("CARGO_BIN_EXE_arugulad"), $tag)
    };
}

/// Turns Labs on or off in a daemon's state dir, as `arugulad flags labs`
/// does (#464): a running daemon follows at once.
pub fn labs(state: &Path, on: bool) {
    for f in arugula_proto::flags::FLAGS {
        arugula_proto::flags::set(state, f.name, on).expect("the state dir takes flags.json");
    }
}

/// The shell test daemons run unless told otherwise: no rc files, so
/// nothing of the user's gets in.
#[cfg(unix)]
pub const SHELL: &str = "bash --norc --noprofile";
/// Windows: PowerShell 7 without its profile or banner.
#[cfg(windows)]
pub const SHELL: &str = "pwsh -NoLogo -NoProfile";

/// A connection to the daemon's local socket: its Unix socket, or on
/// Windows its named pipe (opened as a file: a request and its answer, one
/// after the other, need nothing more).
#[cfg(unix)]
fn connect(sock: &Path) -> std::io::Result<std::os::unix::net::UnixStream> {
    std::os::unix::net::UnixStream::connect(sock)
}

#[cfg(windows)]
fn connect(sock: &Path) -> std::io::Result<std::fs::File> {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(sock) {
            // Every instance busy: the next one is a moment away.
            Err(e) if e.raw_os_error() == Some(231) && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(2))
            }
            r => return r,
        }
    }
}

/// How long a daemon has to come up.
const START: Duration = Duration::from_secs(15);

/// How long a request waits for its answer beyond a `timeout=` it asks
/// the daemon to wait itself (#2035): a failure limit, never a wait. A
/// request nothing answers fails naming itself, with the daemon's log,
/// rather than hanging the test until nextest kills it, saying nothing.
const ANSWER: Duration = Duration::from_secs(90);

/// Where a test daemon's output goes, in its state dir.
const LOG: &str = "daemon.log";

/// How a test daemon starts. Every one gets `--listen 127.0.0.1:0`,
/// `--no-manager-env` and a `--state-dir` of its own, its output goes
/// nowhere, and `NOTIFY_SOCKET` is taken out of its environment (a test run
/// from a service would pass its own on). `ARUGULA_TELEMETRY` is off. `ARUGULA_CHANT` is empty, so
/// it never reads the host's agent config with chant. The rest is the
/// test's to say.
#[derive(Clone, Debug)]
pub struct Builder {
    bin: PathBuf,
    tag: String,
    state: Option<PathBuf>,
    shell: Option<String>,
    args: Vec<OsString>,
    env: Vec<(OsString, Option<OsString>)>,
    block_listen: bool,
    wait: Duration,
    /// Where [`Daemon::fixture`] sessions are written.
    record: Option<PathBuf>,
    /// `$HOME` is `home` in the state dir.
    home_in_state: bool,
    /// Every Labs flag on in the state dir before it starts.
    labs: bool,
}

impl Builder {
    pub fn new(bin: impl Into<PathBuf>, tag: &str) -> Self {
        Self {
            bin: bin.into(),
            tag: tag.to_owned(),
            state: None,
            shell: Some(SHELL.to_owned()),
            args: vec![],
            // No `chant audit --agents` of the host's agent config (#145):
            // every screen rule set runs. A test that wants an inventory
            // points this at a stand-in chant.
            // And never telemetry (M101), whatever the test run's environment.
            env: vec![("ARUGULA_CHANT".into(), Some("".into())), ("ARUGULA_TELEMETRY".into(), Some("off".into()))],
            block_listen: false,
            wait: Duration::from_secs(15),
            record: None,
            home_in_state: false,
            labs: false,
        }
    }

    /// Record client fixtures (#200): each [`Daemon::fixture`] session is
    /// written to `dir` as `<name>.jsonl` when it finishes.
    pub fn record(mut self, dir: impl Into<PathBuf>) -> Self {
        self.record = Some(dir.into());
        self
    }

    /// `$HOME` is a `home` dir in the state dir, made when it starts, and
    /// the XDG dirs are in it (`CLAUDE_CONFIG_DIR` is unset): no file of
    /// the user's gets in, and it goes with the state dir.
    pub fn home_in_state(mut self) -> Self {
        self.home_in_state = true;
        self
    }

    /// Every Labs flag on ([`labs`]) before it starts: a feature's routes
    /// and blocks are refused where its flag is off (#347).
    pub fn labs(mut self) -> Self {
        self.labs = true;
        self
    }

    /// Use this state dir instead of a fresh one under the temp dir. It
    /// isn't emptied first; it's still removed when the daemon is dropped.
    pub fn state_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.state = Some(dir.into());
        self
    }

    /// `--shell`, instead of [`SHELL`].
    pub fn shell(mut self, shell: &str) -> Self {
        self.shell = Some(shell.to_owned());
        self
    }

    /// No `--shell`: the daemon picks, as it does for a user.
    pub fn default_shell(mut self) -> Self {
        self.shell = None;
        self
    }

    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.args.push(arg.as_ref().to_owned());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.args.extend(args.into_iter().map(|a| a.as_ref().to_owned()));
        self
    }

    /// No sandbox provider (no `LOAM_API_URL` from this host's environment):
    /// no machines, whatever this host has.
    pub fn no_provider(self) -> Self {
        self.env_remove("LOAM_API_URL")
    }

    /// `--tailscale-socket` pointing nowhere: tailscaled kept out of it.
    pub fn no_tailscale(self) -> Self {
        self.args(["--tailscale-socket", "/nonexistent/tailscaled.sock"])
    }

    /// `--block-listen 127.0.0.1:0` too; [`Daemon::block_port`] is its port.
    pub fn block_listen(mut self) -> Self {
        self.block_listen = true;
        self
    }

    pub fn env(mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.env.push((key.as_ref().to_owned(), Some(value.as_ref().to_owned())));
        self
    }

    pub fn envs<I, K, V>(mut self, vars: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<OsStr>,
        V: AsRef<OsStr>,
    {
        for (k, v) in vars {
            self = self.env(k, v);
        }
        self
    }

    pub fn env_remove(mut self, key: impl AsRef<OsStr>) -> Self {
        self.env.push((key.as_ref().to_owned(), None));
        self
    }

    /// The daemon's `PATH` (and so its panes' and the programs it looks
    /// for), instead of the test's. A test that must not find something
    /// installed on this host sets one without it.
    pub fn path(self, path: impl AsRef<OsStr>) -> Self {
        self.env("PATH", path)
    }

    /// How long [`Daemon::wait_for`] waits (15 s unless set).
    pub fn wait_secs(mut self, secs: u64) -> Self {
        self.wait = Duration::from_secs(secs);
        self
    }

    /// Start it as a child of the test, and wait until it answers.
    pub fn start(self) -> Daemon {
        let mut d = self.daemon();
        d.start();
        d
    }

    /// Start it as a transient systemd user service (its FD store and
    /// scopes as in production), and wait until it answers. `None`, saying
    /// so, without a user manager. Variables taken out with
    /// [`Builder::env_remove`] don't apply: a service starts with systemd's
    /// environment, plus `PATH` (the test's unless set) and what was set.
    pub fn service(self) -> Option<Daemon> {
        if !user_manager() {
            return None;
        }
        let mut d = self.daemon();
        d.make_home();
        let unit = format!("arugula-test-{}", d.state.file_name().unwrap().to_string_lossy());
        d.run_service(&unit);
        Some(d)
    }

    fn daemon(self) -> Daemon {
        let state = match &self.state {
            Some(s) => s.clone(),
            None => {
                static N: AtomicU32 = AtomicU32::new(0);
                // Short: Unix socket paths are limited to about 100 bytes.
                let n = N.fetch_add(1, Ordering::Relaxed);
                let s = std::env::temp_dir().join(format!("ilg-{}-{}-{n}", self.tag, std::process::id()));
                let _ = std::fs::remove_dir_all(&s);
                s
            }
        };
        let mut b = self;
        if b.labs {
            std::fs::create_dir_all(&state).expect("the state dir");
            labs(&state, true);
        }
        if b.home_in_state {
            let home = state.join("home");
            b = b.env("HOME", &home).env_remove("CLAUDE_CONFIG_DIR");
            for (k, d) in
                [("XDG_CONFIG_HOME", ".config"), ("XDG_DATA_HOME", ".local/share"), ("XDG_STATE_HOME", ".local/state")]
            {
                b = b.env(k, home.join(d));
            }
            b = b.env("XDG_CACHE_HOME", home.join(".cache"));
        }
        Daemon { port: 0, block_port: 0, state, run: Run::Child(None), b }
    }
}

fn setenv(k: &OsStr, v: &OsStr) -> OsString {
    let mut s = OsString::from("--setenv=");
    s.push(k);
    s.push("=");
    s.push(v);
    s
}

/// Take out of `c` every variable the test process inherited whose name
/// starts with `ARUGULA_` or `ILLOGICAL_`: an agent block exports some
/// (`ARUGULA_KEEP_PANES`, `ARUGULA_SOCK`, …) that change what a daemon or CLI
/// does (#682). Call it before the `env(..)` calls a test wants kept.
pub fn scrub_env(c: &mut Command) -> &mut Command {
    for (k, _) in std::env::vars_os() {
        if k.to_str().is_some_and(|k| k.starts_with("ARUGULA_") || k.starts_with("ILLOGICAL_")) {
            c.env_remove(k);
        }
    }
    c
}

/// A [`Command`] for `bin` with [`scrub_env`] applied: what a test runs
/// (`arugulad`, the `arugula` CLI) with only the environment it sets, and
/// telemetry off (M101).
pub fn command(bin: impl AsRef<OsStr>) -> Command {
    let mut c = Command::new(bin);
    scrub_env(&mut c);
    c.env("ARUGULA_TELEMETRY", "off");
    c
}

/// The `arugula` CLI beside the calling package's `arugulad`, built
/// for this test process.
#[macro_export]
macro_rules! arugula_cli {
    () => {
        $crate::cli(env!("CARGO_BIN_EXE_arugulad"))
    };
}

/// The `arugula` CLI beside `arugulad`, built (`cargo build -p arugula`)
/// once per process, and a path of this process's own (#2034). Even a
/// build that changes nothing unlinks and relinks `target/debug/arugula`,
/// and nextest runs each test in its own process: a test running that
/// path while another builds found nothing there. Every build takes a lock
/// and, holding it, links the binary to `test-cli/arugula-<pid>`. That
/// link is to the file that was built, and no build removes it. It goes
/// when the process exits; the next build removes those of processes that
/// were killed, so `target/` keeps none of them.
pub fn cli(arugulad: impl AsRef<Path>) -> &'static Path {
    BIN.get_or_init(|| {
        let shared = arugulad.as_ref().with_file_name(format!("arugula{}", std::env::consts::EXE_SUFFIX));
        let dir = shared.with_file_name("test-cli");
        std::fs::create_dir_all(&dir).unwrap();
        let lock = std::fs::File::create(dir.join(".lock")).unwrap();
        lock.lock().unwrap();
        let status = Command::new(env!("CARGO")).args(["build", "-q", "-p", "arugula"]).status().unwrap();
        assert!(status.success(), "building the CLI");
        // Those of processes that have ended go (their builds' old binaries
        // with them).
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let pid = e.file_name().to_str().and_then(|n| n.strip_prefix("arugula-")?.split('.').next()?.parse().ok());
            if pid.is_some_and(|pid: u32| pid != std::process::id() && !alive(pid)) {
                let _ = std::fs::remove_file(e.path());
            }
        }
        let own = dir.join(format!("arugula-{}{}", std::process::id(), std::env::consts::EXE_SUFFIX));
        let _ = std::fs::remove_file(&own);
        if std::fs::hard_link(&shared, &own).is_err() {
            std::fs::copy(&shared, &own).unwrap();
        }
        #[cfg(unix)]
        // SAFETY: `remove_own` is an `extern "C" fn()` that doesn't unwind.
        unsafe {
            libc::atexit(remove_own);
        }
        own
    })
}

/// This process's CLI, once [`cli`] made it.
static BIN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

#[cfg(unix)]
extern "C" fn remove_own() {
    if let Some(own) = BIN.get() {
        let _ = std::fs::remove_file(own);
    }
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    nix::sys::signal::kill(Pid::from_raw(pid as i32), None) != Err(nix::errno::Errno::ESRCH)
}

/// Windows: a running program's file can't be removed, so the removal
/// itself is the check.
#[cfg(windows)]
fn alive(_: u32) -> bool {
    false
}

enum Run {
    /// A child of the test: what it started goes with it.
    Child(Option<Child>),
    /// A transient systemd user service, by unit name.
    Service(String),
}

/// A running test daemon. Dropping it kills it, kills what its panes left
/// running and removes its state dir; with `ARUGULA_KEEP_TEST_STATE` set
/// the dir stays, and its path is printed.
pub struct Daemon {
    /// Its TCP port (`--listen`).
    pub port: u16,
    /// The block sites' port (`--block-listen`), or 0.
    pub block_port: u16,
    pub state: PathBuf,
    run: Run,
    b: Builder,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.halt();
        if std::env::var_os("ARUGULA_KEEP_TEST_STATE").is_some() {
            strays::kill_programs(&self.state);
            eprintln!("kept {}", self.state.display());
            return;
        }
        strays::remove(&self.state);
    }
}

impl Daemon {
    fn args(&self, listen: &str, block_listen: &str) -> Vec<OsString> {
        let mut a: Vec<OsString> = vec!["--listen".into(), listen.into()];
        if self.b.block_listen {
            a.extend(["--block-listen".into(), block_listen.into()]);
        }
        if let Some(shell) = &self.b.shell {
            a.extend(["--shell".into(), shell.into()]);
        }
        a.push("--no-manager-env".into());
        a.extend(self.b.args.iter().cloned());
        a.extend(["--state-dir".into(), self.state.clone().into()]);
        a
    }

    /// Start it again after [`Daemon::stop`], on the ports it had (a
    /// daemon's first start is [`Builder::start`]).
    pub fn start(&mut self) {
        assert!(matches!(self.run, Run::Child(None)), "start: it's running");
        let first = self.port == 0;
        self.make_home();
        if first {
            let _ = std::fs::remove_file(self.state.join("listen"));
            let _ = std::fs::remove_file(self.state.join("block-listen"));
        }
        let at = |p: u16| if p == 0 { listen::ANY.to_owned() } else { format!("127.0.0.1:{p}") };
        let mut c = command(&self.b.bin);
        std::fs::create_dir_all(&self.state).unwrap();
        let log = std::fs::OpenOptions::new().create(true).append(true).open(self.state.join(LOG)).unwrap();
        c.args(self.args(&at(self.port), &at(self.block_port)))
            .env_remove("NOTIFY_SOCKET")
            .stdout(log.try_clone().unwrap())
            .stderr(log);
        for (k, v) in &self.b.env {
            match v {
                Some(v) => c.env(k, v),
                None => c.env_remove(k),
            };
        }
        self.run = Run::Child(Some(c.spawn().unwrap()));
        if first {
            self.port = self.wait_port("listen");
            if self.b.block_listen {
                self.block_port = self.wait_port("block-listen");
            }
        }
        self.wait_up();
    }

    fn make_home(&self) {
        if self.b.home_in_state {
            std::fs::create_dir_all(self.state.join("home")).unwrap();
        }
    }

    fn wait_port(&mut self, file: &str) -> u16 {
        let deadline = Instant::now() + START;
        loop {
            self.check_alive();
            let port = std::fs::read_to_string(self.state.join(file)).ok();
            if let Some(p) = port.and_then(|a| a.trim().rsplit(':').next()?.parse().ok()) {
                return p;
            }
            assert!(Instant::now() < deadline, "daemon did not start: no port in {}", self.state.join(file).display());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn check_alive(&mut self) {
        if let Run::Child(Some(c)) = &mut self.run
            && let Some(status) = c.try_wait().unwrap()
        {
            self.run = Run::Child(None);
            panic!("daemon exited: {status}");
        }
    }

    /// Wait until it answers on its socket, and (as a child) on its ports.
    /// A service picks new ports each time it starts, so [`Daemon::port`]
    /// is only its first one's.
    pub fn wait_up(&self) {
        let deadline = Instant::now() + START;
        let child = matches!(self.run, Run::Child(_));
        let tcp = |port: u16| port == 0 || TcpStream::connect(("127.0.0.1", port)).is_ok();
        while connect(&self.sock()).is_err()
            || self.raw("GET", "/api/panes", None).0 != 200
            || (child && !(tcp(self.port) && tcp(self.block_port)))
        {
            assert!(Instant::now() < deadline, "daemon did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Set a variable for the next [`Daemon::start`] (one that needs the
    /// port the first start took, say).
    pub fn set_env(&mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) {
        let key = key.as_ref().to_owned();
        self.b.env.retain(|(k, _)| *k != key);
        self.b.env.push((key, Some(value.as_ref().to_owned())));
    }

    /// Stop it the way systemd or a reboot does (SIGTERM: it saves first,
    /// and what it started goes too), and wait for it to exit.
    #[cfg(unix)]
    pub fn stop(&mut self) {
        self.signal(Signal::SIGTERM);
    }

    /// Kill it (SIGKILL: no chance to save), and wait.
    #[cfg(unix)]
    pub fn kill(&mut self) {
        self.signal(Signal::SIGKILL);
    }

    /// Windows: TerminateProcess, which gives it no chance to save (a
    /// console control event can't reach a child with no console).
    #[cfg(windows)]
    pub fn kill(&mut self) {
        let Run::Child(c) = &mut self.run else { panic!("no services on Windows") };
        let mut c = c.take().expect("it isn't running");
        c.kill().unwrap();
        c.wait().unwrap();
    }

    /// Send it a signal it exits on, and wait for it to.
    #[cfg(unix)]
    pub fn signal(&mut self, signal: Signal) {
        let Run::Child(c) = &mut self.run else { panic!("a service stops with systemctl") };
        let mut c = c.take().expect("it isn't running");
        nix::sys::signal::kill(Pid::from_raw(c.id() as i32), signal).unwrap();
        c.wait().unwrap();
    }

    /// The daemon's pid, while it runs as a child.
    pub fn pid(&self) -> Option<u32> {
        match &self.run {
            Run::Child(c) => c.as_ref().map(|c| c.id()),
            Run::Service(_) => None,
        }
    }

    /// The systemd unit, when it runs as a service.
    pub fn unit(&self) -> Option<&str> {
        match &self.run {
            Run::Service(u) => Some(u),
            Run::Child(_) => None,
        }
    }

    /// Start it as the transient service `unit`, and wait until it answers.
    fn run_service(&mut self, unit: &str) {
        let path = self.b.env.iter().rev().find(|(k, _)| k == "PATH").map(|(_, v)| v.clone());
        let path = path.unwrap_or_else(|| std::env::var_os("PATH")).unwrap_or_default();
        let mut c = Command::new("systemd-run");
        c.args(["--user", "--quiet", &format!("--unit={unit}")])
            .args(["-p", "Type=notify", "-p", "NotifyAccess=main", "-p", "FileDescriptorStoreMax=64"])
            .args(["-p", "KillMode=mixed", "-p", "Restart=on-failure", "-p", "RestartSec=100ms"])
            .arg(setenv(OsStr::new("PATH"), &path));
        for (k, v) in &self.b.env {
            if let Some(v) = v
                && k != "PATH"
            {
                c.arg(setenv(k, v));
            }
        }
        c.arg("--").arg(&self.b.bin).args(self.args(listen::ANY, listen::ANY));
        assert!(c.status().is_ok_and(|s| s.success()), "systemd-run failed");
        self.run = Run::Service(format!("{unit}.service"));
        self.port = listen::wait_port(&self.state);
        if self.b.block_listen {
            self.block_port = listen::wait_block_port(&self.state);
        }
        self.wait_up();
    }

    /// A reboot of a service: its unit and the scopes its panes run in are
    /// stopped together, as a shutdown stops everything (#146: the order
    /// is theirs to keep), then it starts again on the same state.
    #[cfg(unix)]
    pub fn reboot_service(&mut self) {
        let unit = self.unit().expect("not a service").to_owned();
        // The scopes of the shims recording into this state dir.
        let shims =
            Command::new("pgrep").args(["-f", "--", &format!("--record {}/", self.state.display())]).output().unwrap();
        let mut scopes: Vec<String> = String::from_utf8_lossy(&shims.stdout)
            .split_whitespace()
            .filter_map(|pid| std::fs::read_to_string(format!("/proc/{pid}/cgroup")).ok())
            .filter_map(|c| Some(c.trim().rsplit('/').next()?.to_owned()))
            .filter(|u| u.ends_with(".scope"))
            .collect();
        scopes.sort();
        scopes.dedup();
        assert!(!scopes.is_empty(), "no pane scopes to stop");
        let mut stop = vec!["stop", unit.as_str()];
        stop.extend(scopes.iter().map(String::as_str));
        assert!(systemctl(&stop), "systemctl stop {stop:?}");
        systemctl(&["reset-failed", &unit]);
        let _ = std::fs::remove_file(self.state.join("listen"));
        let _ = std::fs::remove_file(self.state.join("block-listen"));
        // A stopped transient unit stays loaded a while: start a new one.
        static N: AtomicU32 = AtomicU32::new(0);
        let base = unit.strip_suffix(".service").unwrap();
        let base = base.split_once("-boot").map_or(base, |(b, _)| b);
        self.run_service(&format!("{base}-boot{}", N.fetch_add(1, Ordering::Relaxed)));
    }

    /// `systemctl --user restart` its unit, and wait until it's back.
    pub fn restart_service(&self) {
        let unit = self.unit().expect("not a service");
        assert!(systemctl(&["restart", unit]));
        std::thread::sleep(Duration::from_millis(300));
        self.wait_up();
    }

    /// Kill it if it's running, as dropping it does, but keep its state.
    pub fn halt(&mut self) {
        match &mut self.run {
            Run::Child(c) => {
                if let Some(mut c) = c.take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
            }
            Run::Service(unit) => {
                systemctl(&["stop", unit]);
                systemctl(&["reset-failed", unit]);
            }
        }
    }

    /// Its Unix socket (in the state dir, or where `sock.path` says when
    /// that path would be too long).
    pub fn sock(&self) -> PathBuf {
        match std::fs::read_to_string(self.state.join("sock.path")) {
            Ok(p) => PathBuf::from(p.trim()),
            Err(_) => self.state.join("sock"),
        }
    }

    /// `http://127.0.0.1:<port>`.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// The local token loopback callers show (from `local-token`, or the
    /// file `ARUGULA_LOCAL_TOKEN_FILE` names if the test set that).
    pub fn token(&self) -> String {
        let set = self.b.env.iter().rev().find(|(k, _)| k == "ARUGULA_LOCAL_TOKEN_FILE").and_then(|(_, v)| v.clone());
        let file = set.map(PathBuf::from).unwrap_or_else(|| self.state.join("local-token"));
        std::fs::read_to_string(file).unwrap_or_default().trim().to_owned()
    }

    /// `Authorization` with the local token.
    pub fn bearer(&self) -> String {
        format!("Bearer {}", self.token())
    }

    /// A WebSocket request to `path` on the TCP port, with the local token.
    pub fn ws(&self, path: &str) -> tokio_tungstenite::tungstenite::handshake::client::Request {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let mut req = format!("ws://127.0.0.1:{}{path}", self.port).into_client_request().unwrap();
        req.headers_mut().insert("authorization", self.bearer().parse().unwrap());
        req
    }

    /// The owner trusts `to` (a principal id, `tailnet:…`) with pane or
    /// block `pane` for `minutes` (M14), as the pane menu does, over the
    /// WebSocket. It takes a moment after this returns: wait for it.
    pub fn trust(&self, pane: u64, to: &str, minutes: u32) {
        use tokio_tungstenite::tungstenite::{self, Message};
        let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        let (mut ws, _) = tungstenite::client(self.ws("/ws"), stream).expect("the WebSocket");
        let op = serde_json::json!({ "type": "pane", "pane": pane, "op": { "op": "grant_trust", "to": to, "minutes": minutes } });
        ws.send(Message::Text(op.to_string().into())).unwrap();
        // Closed after it, so the op is read first.
        let _ = ws.close(None);
        while ws.read().is_ok() {}
    }

    /// The owner puts `session` in a project of team `team` from its menu,
    /// over the WebSocket, and waits until its panes say so: the team's
    /// members watch it then (Arugula #1162).
    pub fn in_team_project(&self, session: u64, team: &str) {
        use tokio_tungstenite::tungstenite::{self, Message};
        let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        let (mut ws, _) = tungstenite::client(self.ws("/ws"), stream).expect("the WebSocket");
        let project = serde_json::json!({ "id": format!("prj_{team}"), "name": team, "team": team });
        let set = serde_json::json!({ "op": "set_session_project", "session": session, "project": project });
        ws.send(Message::Text(serde_json::json!({ "type": "intent", "id": 1, "intent": set }).to_string().into()))
            .unwrap();
        let _ = ws.close(None);
        while ws.read().is_ok() {}
        self.wait_for(&format!("session {session} in {team}'s project"), || {
            self.get("/api/panes")
                .as_array()
                .is_some_and(|ps| ps.iter().any(|p| p["session"] == session && p["session_project"]["team"] == team))
        });
    }

    /// One request over the socket (the owner's, so no credential): status
    /// and body, chunks joined. Status 0 if it doesn't answer, and the body
    /// says what happened instead (and whether the daemon still runs).
    pub fn raw(&self, method: &str, path: &str, body: Option<Value>) -> (u16, String) {
        let mut s = match connect(&self.sock()) {
            Ok(s) => s,
            Err(e) => return (0, self.no_answer(&format!("connect: {e}"))),
        };
        // Its own `timeout=` (seconds), and then some.
        let asked = path.split(['?', '&']).find_map(|kv| kv.strip_prefix("timeout=")?.parse().ok()).unwrap_or(0);
        let within = ANSWER + Duration::from_secs(asked);
        #[cfg(unix)]
        let _ = s.set_read_timeout(Some(within));
        let no_answer = |e: std::io::Error| {
            let e = if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) {
                format!("{method} {path}: nothing in {}s", within.as_secs())
            } else {
                format!("{method} {path}: {e}")
            };
            (0, self.no_answer(&e))
        };
        let body = body.map(|b| b.to_string()).unwrap_or_default();
        let wrote = s.write_all(
            format!(
                "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        );
        let mut r = BufReader::new(s);
        let mut line = String::new();
        match r.read_line(&mut line) {
            Err(e) => return no_answer(std::io::Error::new(e.kind(), format!("read: {e} (write: {wrote:?})"))),
            Ok(0) => return (0, self.no_answer(&format!("EOF before a status line (write: {wrote:?})"))),
            Ok(_) if !line.starts_with("HTTP/") => return (0, self.no_answer(&format!("not a status line: {line:?}"))),
            Ok(_) => {}
        }
        let status = line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        let mut chunked = false;
        loop {
            line.clear();
            if let Err(e) = r.read_line(&mut line) {
                return no_answer(e);
            }
            if line.trim().is_empty() {
                break;
            }
            chunked |= line.to_ascii_lowercase().starts_with("transfer-encoding: chunked");
        }
        let mut out = Vec::new();
        if chunked {
            loop {
                line.clear();
                if let Err(e) = r.read_line(&mut line) {
                    return no_answer(e);
                }
                let n = usize::from_str_radix(line.trim(), 16).unwrap_or(0);
                if n == 0 {
                    break;
                }
                let mut chunk = vec![0; n + 2];
                if let Err(e) = r.read_exact(&mut chunk) {
                    return no_answer(e);
                }
                out.extend_from_slice(&chunk[..n]);
            }
        } else if let Err(e) = r.read_to_end(&mut out) {
            return no_answer(e);
        }
        (status, String::from_utf8_lossy(&out).into_owned())
    }

    /// What [`Daemon::raw`] says when nothing answered: why, and whether
    /// the daemon is still running.
    fn no_answer(&self, why: &str) -> String {
        #[cfg(unix)]
        let alive = match self.pid() {
            Some(pid) => match nix::sys::signal::kill(Pid::from_raw(pid as i32), None) {
                // An exited child stays a zombie until the test reaps it;
                // Linux keeps its wait status as the stat's last field.
                Ok(())
                    if let Some(stat) =
                        std::fs::read_to_string(format!("/proc/{pid}/stat")).ok().filter(|s| s.contains(") Z ")) =>
                {
                    let status: i32 = stat.split_whitespace().last().and_then(|s| s.parse().ok()).unwrap_or(-1);
                    match status & 0x7f {
                        0 => format!("daemon {pid} exited with code {}", status >> 8),
                        sig => format!("daemon {pid} killed by signal {sig}"),
                    }
                }
                Ok(()) if std::fs::exists(format!("/proc/{pid}")).unwrap_or(false) => {
                    format!("daemon {pid} still running")
                }
                // No /proc to tell (macOS): alive, or exited and not reaped.
                Ok(()) => format!("daemon {pid} running, or exited and not reaped"),
                Err(e) => format!("daemon {pid} gone: {e}"),
            },
            None => "not a child".to_owned(),
        };
        #[cfg(not(unix))]
        let alive = "";
        // The end of what it logged, to say where it was.
        let log = std::fs::read_to_string(self.state.join(LOG)).unwrap_or_default();
        let tail: Vec<&str> = log.lines().rev().take(40).collect();
        let tail = tail.into_iter().rev().collect::<Vec<_>>().join("\n");
        format!("no answer: {why}; {alive}\nthe end of its log:\n{tail}")
    }

    /// GET over the socket, which must answer 200: its JSON, or its text as
    /// a JSON string.
    pub fn get(&self, path: &str) -> Value {
        let (status, body) = self.raw("GET", path, None);
        assert_eq!(status, 200, "{path}: {body}");
        serde_json::from_str(&body).unwrap_or(Value::String(body))
    }

    /// POST JSON over the socket, which must answer 200 with JSON.
    pub fn post(&self, path: &str, body: Value) -> Value {
        let (status, text) = self.raw("POST", path, Some(body));
        assert_eq!(status, 200, "{path}: {text}");
        serde_json::from_str(&text).unwrap()
    }

    /// PUT JSON over the socket, which must answer 200 with JSON.
    pub fn put(&self, path: &str, body: Value) -> Value {
        let (status, text) = self.raw("PUT", path, Some(body));
        assert_eq!(status, 200, "{path}: {text}");
        serde_json::from_str(&text).unwrap()
    }

    /// One request over TCP with these headers and no others (no
    /// credential unless given; `Host` is `127.0.0.1:<port>` unless given):
    /// status, head (lowercase) and body.
    pub fn tcp(&self, method: &str, path: &str, headers: &[(&str, &str)], body: Option<&str>) -> (u16, String, String) {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        let body = body.unwrap_or_default();
        let mut req = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
        if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")) {
            req.push_str(&format!("Host: 127.0.0.1:{}\r\n", self.port));
        }
        for (k, v) in headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        req.push_str(body);
        s.write_all(req.as_bytes()).unwrap();
        let mut res = Vec::new();
        s.read_to_end(&mut res).unwrap();
        let res = String::from_utf8_lossy(&res).into_owned();
        let (head, body) = res.split_once("\r\n\r\n").unwrap_or((&res, ""));
        let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, head.to_ascii_lowercase(), body.to_owned())
    }

    /// Wait until `f` holds, for as long as the builder said (15 s unless
    /// set).
    pub fn wait_for(&self, what: &str, f: impl FnMut() -> bool) {
        wait_for(what, self.b.wait, f);
    }
}

/// Wait until `f` holds, checking every 50 ms; panics after `timeout`.
pub fn wait_for(what: &str, timeout: Duration, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + timeout;
    while !f() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Whether there's a systemd user manager to start a test's daemon under,
/// saying so when there isn't. With `ARUGULA_REQUIRE_SYSTEMD=1` (CI, whose
/// runners boot systemd: arugula#735) its absence fails the test instead,
/// so those tests can't quietly stop running.
pub fn user_manager() -> bool {
    if systemctl(&["show-environment"]) {
        return true;
    }
    assert!(
        std::env::var_os("ARUGULA_REQUIRE_SYSTEMD").is_none_or(|v| v != "1"),
        "no systemd user manager (`systemctl --user show-environment` failed), and ARUGULA_REQUIRE_SYSTEMD=1"
    );
    eprintln!("no systemd user manager; skipping");
    false
}

/// `systemctl --user`, and whether it worked.
pub fn systemctl(args: &[&str]) -> bool {
    Command::new("systemctl").arg("--user").args(args).output().is_ok_and(|o| o.status.success())
}

/// A test's scratch dir (fake tools, a forge's files), by its real path: on
/// macOS the temp dir is /var, which is /private/var. Deleted when dropped.
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(tag: &str) -> Self {
        let d = std::env::temp_dir().join(format!("ilg-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Self(d.canonicalize().unwrap())
    }
}

impl std::ops::Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
