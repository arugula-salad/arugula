//! The CLI as a client of your account on Arugula control.
//!
//! `arugula login` (aru-141, #998) signs this CLI in the way the desktop
//! app signs in (control's `/auth/app`): it makes a verifier it keeps,
//! listens on a loopback port and prints control's link. A signed-in
//! browser that clicks Allow hands a one-time grant to that port (or the
//! person pastes the address the browser lands on, when it's on another
//! computer), and the CLI swaps the grant and its verifier for a session of
//! the account, kept in the config dir (`cli-session.json`). No key and no
//! certificate: control decides who reaches a machine. The session is a
//! CLI's (it asks with the `cli` feature, Arugula #1018): control lets it
//! do what a CLI does and nothing only a browser's page does (approving,
//! passkeys), since agents on this machine can read its file. A control
//! that doesn't answer `"kind": "cli"` is older than that, and would make
//! it the app's session: the CLI doesn't go on with it (#1151).
//!
//! Then `--host NAME` finds names that aren't in the local daemon's host
//! list in control's directory, and opens a Noise channel to the machine
//! with a key made for that channel alone and a machine token from control
//! (`POST /api/machines/{id}/token`) in its first message: straight to a URL
//! the machine lists, else through control's relay. The daemon checks the
//! token and nothing else about the CLI. The machine's Noise key is the one
//! control's directory gives (#994), else the certificate listed beside it.
//!
//! A CLI that logged in as a `cli` device of the account (M49, with
//! `cli-key` and `cli-control.json`, from `arugula login --device`) isn't
//! logged in any more: Arugula takes no device keys (#1007), so it's told
//! to run `arugula login` again, and `arugula logout` or that login
//! removes the old files.
//!
//! Each HTTP connection the commands make is a request carried over that
//! one channel ([`Link::stream`]), so `run`, `ls`, `capture` and the rest
//! work unchanged. An answer with no end (`events --follow`, `tail
//! --follow`) comes back in parts as it's written. A WebSocket to `/ws`
//! (`attach`) is the channel's own protocol messages, which the
//! channel already carries: the daemon makes each channel a client of its
//! own, so one `/ws` per command.

#[cfg(unix)]
use std::os::unix::net::UnixStream;
/// Windows: the HTTP client's end of a carried connection is a loopback
/// TCP pair ([`pair`]).
#[cfg(not(unix))]
type UnixStream = std::net::TcpStream;
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, ErrorKind, IsTerminal, Read, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use anyhow::{Context, bail};
use arugula_control_wire::{
    self as wire,
    machine_token::{TokenHello, token_path},
    maintenance,
};
use arugula_e2e::{
    Cert, DeviceKeys, Kind,
    channel::{Channel, Initiator, Msg, Refusal, RequestHead, prologue},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tungstenite::{Message, WebSocket};

use crate::http::{Stream, Target, Url, json_answer, send_on};

/// What a device login from before #1007 left (`arugula login --device`):
/// its key, and what it pinned. Read only to say it's no longer taken.
const OLD_KEY_FILE: &str = "cli-key";
const OLD_STATE_FILE: &str = "cli-control.json";
/// A session from a browser's Allow (aru-141).
const SESSION_FILE: &str = "cli-session.json";
/// How long a direct URL gets before the relay is tried.
const DIRECT_TIMEOUT: Duration = Duration::from_secs(3);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);

fn config_dir() -> PathBuf {
    arugula_proto::dirs::config_dir().unwrap_or_else(|| PathBuf::from(".config/arugula"))
}

/// What a command that needs control says when this CLI holds only a
/// device login from before #1007.
const DEVICE_LOGIN_GONE: &str = "this CLI signed in with a device key (`arugula login --device`), which Arugula no longer takes: run `arugula login` again";

/// Whether `dir` holds a device login from before #1007.
fn old_device_login(dir: &std::path::Path) -> bool {
    dir.join(OLD_STATE_FILE).exists() || dir.join(OLD_KEY_FILE).exists()
}

/// Remove a device login from before #1007, if there is one: whether there was.
fn remove_old_device_login(dir: &std::path::Path) -> anyhow::Result<bool> {
    let mut had = false;
    for file in [OLD_STATE_FILE, OLD_KEY_FILE] {
        match fs::remove_file(dir.join(file)) {
            Ok(()) => had = true,
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(|| format!("removing {}", dir.join(file).display())),
        }
    }
    Ok(had)
}

/// What `arugula login` keeps since aru-141: a session of the account,
/// from a browser that allowed it, as the desktop app's window has one.
#[derive(Serialize, Deserialize)]
struct SavedSession {
    url: String,
    /// The session's cookie, `name=value`, as control set it.
    cookie: String,
    account: String,
    #[serde(default)]
    login: String,
}

/// `value` as JSON in the config dir's `file`, readable by this user only.
fn write_private<T: Serialize>(file: &str, value: &T) -> anyhow::Result<()> {
    let dir = config_dir();
    fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!("{file}.tmp"));
    let mut f = fs::OpenOptions::new();
    f.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut f, 0o600);
    f.open(&tmp)?.write_all(serde_json::to_string_pretty(value)?.as_bytes())?;
    fs::rename(&tmp, dir.join(file))?;
    Ok(())
}

/// This CLI, signed in with a session from a browser's Allow (aru-141).
pub struct Enrolled {
    /// The control it's logged in to (Arugula #681: `arugula access` asks
    /// it for a machine's powers only when the machine is joined there).
    pub(crate) url: String,
    account: String,
    /// The session's cookie, `name=value`.
    cookie: String,
}

/// `ARUGULA_DEBUG_HTTP=1`: each call to control says on stderr how long it
/// took and what control's `Server-Timing` said.
fn debug_http() -> bool {
    std::env::var("ARUGULA_DEBUG_HTTP").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// Control gave no machine token: signed out, not let in to the machine,
/// or a control that gives none at all or doesn't know the machine.
#[derive(Debug)]
struct NoToken {
    said: String,
}

impl std::fmt::Display for NoToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Arugula cloud gave no token for this machine: {}", self.said)
    }
}

impl std::error::Error for NoToken {}

/// The machine's answer to a channel opened with a machine token: a
/// refusal, with its code (`machine-token`: the token wasn't taken;
/// `malformed`: a daemon from before machine tokens).
#[derive(Debug)]
struct Refused {
    code: String,
    message: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.code == "malformed" {
            write!(f, "the machine's arugulad is older than machine tokens (0.70.4): update it there")
        } else {
            write!(f, "the machine refused its token: {}", self.message)
        }
    }
}

impl std::error::Error for Refused {}

/// The machine (or control for it) answered, so no other route would do
/// better.
fn answered(e: &anyhow::Error) -> bool {
    e.downcast_ref::<NoToken>().is_some() || e.downcast_ref::<Refused>().is_some()
}

/// The machine refused the token itself (`machine-token`), so a new one may
/// do: as the page does, ask once more. A machine refuses a token issued
/// before it started, which right after a restart can be a fresh one when
/// control's clock is behind the machine's.
fn token_refused(e: &anyhow::Error) -> bool {
    e.downcast_ref::<Refused>().is_some_and(|r| r.code == "machine-token")
}

/// `connect` once, and again with a new token if the machine refused the
/// first ([`token_refused`]).
fn with_new_token<T>(mut connect: impl FnMut() -> anyhow::Result<T>) -> anyhow::Result<T> {
    match connect() {
        Err(e) if token_refused(&e) => connect(),
        r => r,
    }
}

/// What control says of a machine token it made a viewer's because of how
/// this CLI signed in (#1207): `"limited": true`, with what to do. None for
/// any other, and from a control from before.
fn limited(v: &Value) -> Option<String> {
    if v["limited"] != json!(true) {
        return None;
    }
    let say = v["say"].as_str().filter(|s| !s.trim().is_empty());
    Some(say.map_or_else(
        || "this CLI's sign-in is a viewer here: `arugula login` again to use it fully".into(),
        str::to_owned,
    ))
}

/// Request headers this CLI adds, by name.
type Headers = Vec<(&'static str, String)>;

/// A Noise public key in hex, as control lists one.
fn noise_key(hex: &str) -> Option<[u8; 32]> {
    let hex = hex.trim();
    if hex.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(out)
}

impl Enrolled {
    /// This CLI's session, if it's signed in. A device login from before
    /// #1007, with no session, is an error that says to log in again.
    pub fn load() -> anyhow::Result<Option<Self>> {
        Self::load_in(&config_dir())
    }

    fn load_in(dir: &std::path::Path) -> anyhow::Result<Option<Self>> {
        match Self::session_in(dir)? {
            Some(e) => Ok(Some(e)),
            None if old_device_login(dir) => bail!("{DEVICE_LOGIN_GONE}"),
            None => Ok(None),
        }
    }

    /// The session saved in `dir`, if there is one.
    fn session_in(dir: &std::path::Path) -> anyhow::Result<Option<Self>> {
        let Ok(text) = fs::read_to_string(dir.join(SESSION_FILE)) else { return Ok(None) };
        let s: SavedSession =
            serde_json::from_str(&text).with_context(|| format!("reading {}", dir.join(SESSION_FILE).display()))?;
        Ok(Some(Self { url: s.url, account: s.account, cookie: s.cookie }))
    }

    fn url(&self) -> anyhow::Result<Url> {
        Url::parse(&self.url)
    }

    /// A CLI signed in at `url`, for a command's test against a server of
    /// the test's own.
    #[cfg(test)]
    pub(crate) fn for_tests(url: String) -> Self {
        Self::for_tests_session(url, "ilg_session=test")
    }

    /// A CLI signed in at `url` with a session's `cookie`, for a test.
    #[cfg(test)]
    pub(crate) fn for_tests_session(url: String, cookie: &str) -> Self {
        Self { url, account: "a".into(), cookie: cookie.into() }
    }

    /// Control's URL, as this CLI logged in to it.
    pub fn control_url(&self) -> &str {
        &self.url
    }

    /// The account this CLI is logged in as.
    pub fn account(&self) -> &str {
        &self.account
    }

    /// Control's origin, as its own page sends it: what a request riding on
    /// a session's cookie says it's from.
    fn origin(&self) -> String {
        self.url.trim_end_matches('/').to_owned()
    }

    /// Who's asking, for a request to control: the session's cookie, and
    /// control's own origin, which a change made with a cookie needs.
    fn auth_headers(&self) -> Headers {
        vec![("Cookie", self.cookie.clone()), ("Origin", self.origin())]
    }

    /// A request to control, as this CLI. It waits out a maintenance window
    /// on control's chat and Cloud routes (M141, `grants` is one) for up to
    /// five minutes, saying so on stderr; which 503s are sent again is
    /// [`maintenance::may_retry`]'s.
    pub(crate) fn api(&self, method: &str, path: &str, body: Option<&Value>) -> anyhow::Result<Value> {
        let (status, got) = self.api_raw(method, path, body)?;
        // A route only a browser's page calls (#1018) refuses a CLI's
        // session with `page_only`, which isn't the session ending.
        let page_only = || serde_json::from_slice::<Value>(&got).is_ok_and(|v| v["reason"] == "page_only");
        if status == 401 && !page_only() {
            bail!(
                "this CLI's sign-in to Arugula cloud at {} has ended: `arugula logout`, then `arugula login` again",
                self.url
            );
        }
        json_answer(status, got).map_err(|e| e.context(format!("control at {}", self.url)))
    }

    /// [`api`](Self::api)'s answer as it came, status and body: for one
    /// that isn't JSON (an export as Markdown), or a status to tell apart.
    pub(crate) fn api_raw(&self, method: &str, path: &str, body: Option<&Value>) -> anyhow::Result<(u16, Vec<u8>)> {
        let bytes = body.map(|b| b.to_string()).unwrap_or_default();
        let u = self.url()?;
        let mut waits = maintenance::Waits::new(maintenance::Patience::AGENT);
        let auth = self.auth_headers();
        // It reads the desktop app's `app` certificates (control leaves
        // them out for CLIs from before them).
        let mut headers = vec![("Content-Type", "application/json"), (wire::FEATURES_HEADER, wire::APP_DEVICES)];
        headers.extend(auth.iter().map(|(k, v)| (*k, v.as_str())));
        loop {
            let began = std::time::Instant::now();
            let res = send_on(
                u.connect(Some(Duration::from_secs(10)))?,
                method,
                path,
                &u.authority,
                &headers,
                bytes.as_bytes(),
            )
            .with_context(|| format!("asking control at {}", self.url))?;
            let (status, asked) = (res.status, maintenance::retry_after(res.header("retry-after")));
            let timing = res.header("server-timing").map(str::to_owned);
            let got = res.bytes().with_context(|| format!("reading control at {}", self.url))?;
            if debug_http() {
                // Where the time went (docs/control-ops.md, "Where a
                // request's time goes"): the whole call as this CLI saw
                // it, connecting included, and control's Server-Timing.
                eprintln!(
                    "arugula: {method} {path}: {status} in {:.1} ms; server-timing: {}",
                    began.elapsed().as_secs_f64() * 1e3,
                    timing.as_deref().unwrap_or("(none)")
                );
            }
            if maintenance::may_retry(method, status, &got)
                && let Some(wait) = waits.next(asked)
            {
                eprintln!("arugula: control is busy (maintenance, most likely): trying again in {}s", wait.as_secs());
                std::thread::sleep(wait);
                continue;
            }
            if maintenance::is_maintenance(status, &got) {
                bail!("{}", maintenance::MAINTENANCE_SAID);
            }
            return Ok((status, got));
        }
    }

    /// The machines control lists: the account's own, its teams', those
    /// shared with it and the cloud workspaces of its projects. Control
    /// decides who reaches them (aru-141), so each is listed as control
    /// gives it, with its Noise key.
    pub fn directory(&self) -> anyhow::Result<Vec<Listed>> {
        let v = self.api("GET", "/api/directory", None)?;
        Ok(v["daemons"].as_array().into_iter().flatten().filter_map(listed).collect())
    }

    /// The Noise key of one of the account's own machines, from the
    /// certificates control lists for it: for a directory from before
    /// control gave each machine's key (#994).
    fn own_noise(&self, id: &str) -> anyhow::Result<Option<String>> {
        let v = self.api("GET", "/api/devices", None)?;
        let certs: Vec<Cert> = serde_json::from_value(v["certs"].clone()).unwrap_or_default();
        Ok(certs.into_iter().find(|c| c.device == id && c.kind == Kind::Daemon).map(|c| c.noise))
    }

    /// A machine token for machine `id`, fresh: the daemon takes each once.
    /// With it, what control says when it made the token a viewer's because
    /// of how this CLI signed in (`limited`, #1207): what to do about it.
    fn machine_token(&self, id: &str) -> anyhow::Result<(String, Option<String>)> {
        let (status, body) = self.api_raw("POST", &token_path(id), Some(&json!({})))?;
        let v = serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null);
        match v["token"].as_str() {
            Some(t) if status == 200 && !t.is_empty() => Ok((t.to_owned(), limited(&v))),
            _ => {
                let said = v["error"].as_str().or(v["reason"].as_str()).map_or(format!("HTTP {status}"), str::to_owned);
                Err(NoToken { said }.into())
            }
        }
    }

    /// The relay's WebSocket for machine `id`, and how to ask for it.
    fn relay(&self, id: &str) -> anyhow::Result<(Url, String, Headers)> {
        let c = self.url()?;
        let path = format!("/api/relay/c/{id}");
        let ws = format!("{}://{}{path}", if c.tls { "wss" } else { "ws" }, c.authority);
        // A cookie's WebSocket comes from control's own page.
        let mut headers = self.auth_headers();
        // A hosted machine that's asleep is woken (M182): the CLI opens a
        // machine only when someone asks it to.
        headers.push(("x-arugula-wake", "1".into()));
        Ok((c, ws, headers))
    }

    /// A channel to `machine`: with a machine token (aru-141), direct first,
    /// then through the relay.
    pub fn open(&self, machine: &Listed) -> anyhow::Result<Link> {
        let noise = match &machine.noise {
            Some(n) => Some(n.clone()),
            None => self.own_noise(&machine.id)?,
        };
        let Some(key) = noise.as_deref().and_then(noise_key) else {
            bail!("control lists {}, but gives no key to reach it with", machine.name);
        };
        self.open_token(machine, key).with_context(|| format!("can't reach {}", machine.name))
    }

    /// [`open`](Self::open) with a machine token, each try with a new one.
    fn open_token(&self, machine: &Listed, noise: [u8; 32]) -> anyhow::Result<Link> {
        let daemon = Daemon { id: &machine.id, noise };
        // Said once per channel, however many tokens it asks for.
        let told = std::cell::Cell::new(false);
        let token = || {
            let (t, say) = self.machine_token(&machine.id)?;
            if let Some(say) = say
                && !told.replace(true)
            {
                eprintln!("arugula: {}: {say}", machine.name);
            }
            Ok(t)
        };
        let mut errors = Vec::new();
        for u in &machine.urls {
            let Ok(url) = Url::parse(u) else { continue };
            let ws = format!("{}://{}/e2e", if url.tls { "wss" } else { "ws" }, url.authority);
            let route = format!("direct {u}, with a machine token");
            match with_new_token(|| Link::connect(&url, &ws, &[], &daemon, &token, Some(DIRECT_TIMEOUT), route.clone()))
            {
                Ok(l) => return Ok(l),
                Err(e) if answered(&e) => return Err(e),
                Err(e) => errors.push(format!("{u}: {e:#}")),
            }
        }
        let (c, ws, headers) = self.relay(&machine.id)?;
        let headers: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let route = "relayed through control, with a machine token".to_owned();
        match with_new_token(|| Link::connect(&c, &ws, &headers, &daemon, &token, None, route.clone())) {
            Ok(l) => Ok(l),
            Err(e) if answered(&e) => Err(e),
            Err(e) => {
                errors.push(format!("the relay: {e:#}"));
                bail!("can't reach {} ({})", machine.name, errors.join("; "))
            }
        }
    }
}

/// A machine in control's directory.
#[derive(Deserialize, Clone, Debug)]
pub struct Listed {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub online: bool,
    /// Another account's machine (a team's, or shared): that account.
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub owner_name: Option<String>,
    /// The team it's in, if any.
    #[serde(default)]
    pub team: Option<String>,
    /// Its Noise key, hex, as control gives it (#994), else from the
    /// certificate listed beside it (a hosted machine's, or another
    /// account's chain): what a channel with a machine token is opened to.
    /// None for one of the account's own from an older control: its
    /// certificate in `/api/devices` says it.
    #[serde(default)]
    pub noise: Option<String>,
    /// A cloud workspace's machine (M178): through the relay only.
    #[serde(skip)]
    pub hosted: bool,
}

impl Listed {
    /// Whose it is, for another account's machine.
    pub fn owner(&self) -> String {
        match (&self.owner_name, &self.account) {
            (Some(n), _) if !n.is_empty() => n.clone(),
            (_, Some(a)) => format!("account {}", &a[..a.len().min(8)]),
            _ => String::new(),
        }
    }
}

/// A directory entry. A hosted machine (M178) is reached only through the
/// relay: whatever the entry says, it has no direct URLs here.
fn listed(d: &Value) -> Option<Listed> {
    let mut m = serde_json::from_value::<Listed>(d.clone()).ok()?;
    let hosted = d.get("hosted").is_some_and(|h| !h.is_null());
    m.hosted = hosted;
    if hosted {
        m.urls.clear();
    }
    if m.noise.is_none() {
        // Control's word for its key, as the page takes it (`tokenEntry`).
        m.noise = if hosted {
            d["hosted"]["cert"]["noise"].as_str().map(str::to_owned)
        } else {
            d["chain"]["certs"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|c| c["device"] == m.id.as_str() && c["kind"] == "daemon")
                .and_then(|c| c["noise"].as_str())
                .map(str::to_owned)
        };
    }
    Some(m)
}

/// `--host NAME` through control: `None` when this CLI isn't logged in or
/// control doesn't list the name.
pub fn target(host: &str) -> anyhow::Result<Option<Target>> {
    let Some(e) = Enrolled::load()? else { return Ok(None) };
    let list = e.directory()?;
    let Some(m) = list.iter().find(|m| m.name == host).or_else(|| list.iter().find(|m| m.id == host)) else {
        return Ok(None);
    };
    let link = e.open(m)?;
    if verbose() {
        eprintln!("arugula: {}: {}", m.name, link.route);
    }
    Ok(Some(Target::Control(Arc::new(link))))
}

fn verbose() -> bool {
    std::env::var("ARUGULA_VERBOSE").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// `arugula hosts`' control part: the URL logged in to and its machines.
pub fn listing() -> anyhow::Result<Option<(String, Vec<Listed>)>> {
    let Some(e) = Enrolled::load()? else { return Ok(None) };
    let list = e.directory()?;
    Ok(Some((e.url.clone(), list)))
}

/// Whether this CLI is logged in to a control.
pub fn logged_in() -> bool {
    config_dir().join(SESSION_FILE).exists()
}

// ---------------------------------------------------------------- login

/// Where a browser that allowed the sign-in hands this CLI its grant, on
/// the loopback port it listens on (control's `app_login.rs`).
const LOOPBACK_PATH: &str = "/arugula-signin";

/// Control at this URL is older than a CLI's own kind of session (Arugula
/// #1018): it didn't answer `"kind": "cli"`, so the session it would give
/// is the desktop app's, which does what only a browser's page should.
#[derive(Debug)]
struct OlderControl(String);

impl std::fmt::Display for OlderControl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Arugula cloud at {} is older than this CLI's sign-in from a browser: it needs updating before this CLI can sign in",
            self.0
        )
    }
}

impl std::error::Error for OlderControl {}

/// `arugula login` (the default since #1151): a session of the account at
/// `url`, from a browser that allows it (aru-141), the way the desktop app
/// signs in: a verifier this CLI keeps, a ticket from control for it, and
/// the grant the browser hands to this CLI's loopback port once someone
/// signed in clicks Allow. Only this CLI can swap the grant, since only it
/// holds the verifier. A control older than a CLI's session (#1018) is an
/// error ([`OlderControl`]) before any link is shown.
///
/// `machine` is this computer's machine, its id in control's directory
/// (from its daemon), which the session is held to (#1207): it reaches
/// other machines fully for a while after the browser's Allow, and as a
/// viewer after that. Logged in already to the same control, it signs in
/// again, which renews that, and ends the session it had. A device login
/// from before #1007 is removed once it's signed in.
pub fn login(url: &str, name: &str, machine: Option<&str>) -> anyhow::Result<()> {
    let url = url.trim_end_matches('/').to_owned();
    let dir = config_dir();
    let had = match Enrolled::session_in(&dir)? {
        Some(e) if e.url != url && e.api_raw("GET", "/api/me", None).is_ok_and(|(s, _)| s != 401) => {
            bail!("this CLI is already logged in to {} (`arugula logout` first)", e.url)
        }
        // Signed in here already: again, to renew it. One whose session
        // has ended is signed in again too.
        had => had,
    };
    let s = sign_in(&url, name, machine, |link, secs| {
        println!();
        println!("  To sign this terminal ({name}) in, open");
        println!();
        println!("    {link}");
        println!();
        println!("  in a browser that's signed in to Arugula cloud, and click Allow there.");
        println!("  If that browser is on another computer, it can't reach this one afterwards:");
        println!("  copy the address it shows then, and paste it here.");
        println!();
        println!("  Waiting (the link lasts {} minutes)…", secs / 60);
        let _ = std::io::stdout().flush();
        if std::io::stdout().is_terminal() {
            crate::util::open_in_browser(link);
        }
    })?;
    write_private(SESSION_FILE, &s)?;
    // Best effort: the session is saved whatever happens to the old files.
    let _ = remove_old_device_login(&dir);
    // The session it had ends (best effort): the new one replaces it.
    if let Some(e) = had {
        let _ = e.api_raw("POST", "/auth/logout", None);
    }
    println!();
    let who = if s.login.is_empty() { String::new() } else { format!(" as {}", s.login) };
    println!("  Signed in{who}. `arugula hosts` lists your machines; `--host NAME` reaches one.");
    Ok(())
}

/// [`login`]'s exchange with control: a ticket (naming `machine`, the one
/// this CLI runs on, #1207), its link (`show` says it, with how many
/// seconds it lasts), the grant, and the session it's swapped for, with
/// the account it's of.
fn sign_in(url: &str, name: &str, machine: Option<&str>, show: impl FnOnce(&str, u64)) -> anyhow::Result<SavedSession> {
    use sha2::{Digest, Sha256};
    let u = Url::parse(url)?;
    if !u.tls && !private_host(&u.host) {
        bail!("control's URL must be https:// (or http on loopback or a private network, for testing)");
    }
    let verifier = hex(&arugula_e2e::random::<32>());
    let challenge = hex(&Sha256::digest(verifier.as_bytes()));
    let listener =
        std::net::TcpListener::bind("127.0.0.1:0").context("can't listen on this computer for the sign-in")?;
    let port = listener.local_addr()?.port();
    // `cli` (#1018): the session is a CLI's, not the app's.
    let mut ask = json!({ "name": name, "challenge": challenge, "port": port, "features": ["no-code", "cli"] });
    if let Some(m) = machine {
        ask["machine"] = json!(m);
    }
    let ask = ask.to_string();
    let res = send_on(
        u.connect(Some(Duration::from_secs(10))).with_context(|| format!("can't reach control at {url}"))?,
        "POST",
        "/auth/app",
        &u.authority,
        &[("Content-Type", "application/json")],
        ask.as_bytes(),
    )?;
    let t =
        json_answer(res.status, res.bytes()?).with_context(|| format!("control at {url} didn't start a sign-in"))?;
    if t["kind"] != "cli" {
        return Err(OlderControl(url.to_owned()).into());
    }
    let ticket = t["ticket"].as_str().filter(|t| !t.is_empty() && t.bytes().all(|c| c.is_ascii_hexdigit()));
    let ticket = ticket.context("control's answer has no ticket")?.to_owned();
    let link = t["url"].as_str().filter(|l| l.starts_with("https://") || l.starts_with("http://"));
    let link = link.context("control's answer has no link")?;
    let secs = t["expires_in_secs"].as_u64().unwrap_or(600);
    show(link, secs);
    let grant = await_grant(&listener, &ticket, Instant::now() + Duration::from_secs(secs))?;
    let body = json!({ "grant": grant, "verifier": verifier }).to_string();
    let res = send_on(
        u.connect(Some(Duration::from_secs(10)))?,
        "POST",
        &format!("/auth/app/{ticket}/redeem"),
        &u.authority,
        // No origin: control takes a CLI's ticket from the CLI that asked.
        &[("Content-Type", "application/json")],
        body.as_bytes(),
    )?;
    let set = res.header("set-cookie").and_then(|c| c.split(';').next()).map(str::trim).map(str::to_owned);
    let status = res.status;
    if !(200..300).contains(&status) {
        json_answer(status, res.bytes()?).context("control didn't sign this CLI in")?;
    }
    let cookie = set.filter(|c| c.contains('=')).context("control signed this CLI in, but sent no session")?;
    let e = Enrolled { url: url.to_owned(), account: String::new(), cookie: cookie.clone() };
    let me = e.api("GET", "/api/me", None).context("reading who this CLI is signed in as")?;
    let account = me["account"].as_str().filter(|a| !a.is_empty()).context("control didn't say which account")?;
    let login = me["login"].as_str().filter(|l| !l.is_empty()).or(me["name"].as_str()).unwrap_or_default();
    Ok(SavedSession { url: url.to_owned(), cookie, account: account.to_owned(), login: login.to_owned() })
}

/// The grant for `ticket`, when the browser that allowed it brings it to
/// the loopback port (`GET /arugula-signin?ticket=…&grant=…`), or when the
/// person pastes the address it went to; none past `deadline`.
fn await_grant(listener: &std::net::TcpListener, ticket: &str, deadline: Instant) -> anyhow::Result<String> {
    listener.set_nonblocking(true)?;
    let pasted = std::io::stdin().is_terminal().then(|| {
        let (tx, rx) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { return };
                if tx.send(line).is_err() {
                    return;
                }
            }
        });
        rx
    });
    loop {
        if Instant::now() > deadline {
            bail!("nobody allowed it in time; run `arugula login` again for a new link");
        }
        if let Some(rx) = &pasted
            && let Ok(line) = rx.try_recv()
        {
            match grant_in(&line, ticket) {
                Some(g) => return Ok(g),
                None if line.trim().is_empty() => {}
                None => println!("  That isn't this sign-in's address: paste the whole address the browser went to."),
            }
        }
        let conn = match listener.accept() {
            Ok((c, _)) => c,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(e) => return Err(e).context("listening for the sign-in"),
        };
        let _ = conn.set_nonblocking(false);
        let _ = conn.set_read_timeout(Some(Duration::from_secs(5)));
        let mut line = String::new();
        if BufReader::new(&conn).read_line(&mut line).is_err() {
            continue;
        }
        let target = line.split_whitespace().nth(1).unwrap_or_default();
        let grant = target.starts_with(&format!("{LOOPBACK_PATH}?")).then(|| grant_in(target, ticket)).flatten();
        let reply = match &grant {
            Some(_) => {
                let page = "<!doctype html><meta charset=utf-8><title>Arugula CLI</title>\
                            <p style=\"font:16px system-ui;margin:3em\">Signed in. You can close this tab and go back to the terminal.</p>";
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                    page.len()
                )
            }
            None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned(),
        };
        let _ = (&conn).write_all(reply.as_bytes());
        if let Some(g) = grant {
            return Ok(g);
        }
    }
}

/// The grant in an address the browser was sent to for `ticket`: the
/// loopback request's target, or the whole address as pasted.
fn grant_in(address: &str, ticket: &str) -> Option<String> {
    let query = address.trim().split_once('?')?.1;
    let query = query.split(['#', ' ']).next().unwrap_or_default();
    let param = |k: &str| query.split('&').find_map(|kv| kv.strip_prefix(k)?.strip_prefix('='));
    if param("ticket")? != ticket {
        return None;
    }
    let grant = param("grant")?;
    (!grant.is_empty() && grant.len() <= 256 && grant.bytes().all(|c| c.is_ascii_hexdigit())).then(|| grant.to_owned())
}

/// `arugula logout`: end the session (control too, if it's reached), and
/// remove a device login from before #1007 if one is left.
pub fn logout() -> anyhow::Result<()> {
    let dir = config_dir();
    let session = Enrolled::session_in(&dir)?;
    let had_device = remove_old_device_login(&dir)?;
    match session {
        Some(e) => {
            // Best effort: the file goes whatever control says.
            let _ = e.api_raw("POST", "/auth/logout", None);
            fs::remove_file(dir.join(SESSION_FILE))?;
            println!("Logged out of {}.", e.url);
        }
        None if had_device => println!("Removed this CLI's device login, which Arugula no longer takes."),
        None => println!("Not logged in."),
    }
    Ok(())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Loopback or a private address (or `localhost`): plain http is allowed
/// there, for tests and labs.
fn private_host(host: &str) -> bool {
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(v4)) => v4.is_loopback() || v4.is_private(),
        Ok(std::net::IpAddr::V6(v6)) => v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00,
        Err(_) => host == "localhost",
    }
}

// ---------------------------------------------------------------- the channel

/// One part of an answer: (status, content type, body, more to come).
type Part = (u16, Option<String>, Vec<u8>, bool, std::collections::BTreeMap<String, String>);
type Reply = mpsc::Sender<Part>;

/// What the socket's thread is given.
enum Out {
    /// A message to seal and send; a request's answer goes to `Reply`.
    Send(Msg, Option<Reply>),
    /// Where the daemon's protocol messages go from now on (the `/ws` of
    /// this command), and how to wake whoever reads them.
    Sink(mpsc::Sender<Msg>, crate::wake::Waker),
}

/// What the daemon sends before a `/ws` is there to take it (its hello,
/// first of all) is kept, up to this much.
const EARLY_MAX: usize = 64 << 20;

/// One Noise channel to a machine, shared by every request a command makes.
/// A thread owns the socket: it seals what's queued, in order, and hands
/// each response to the request waiting for it.
pub struct Link {
    out: Mutex<mpsc::Sender<Out>>,
    waker: crate::wake::Waker,
    next: AtomicU32,
    /// How it got there, in words.
    pub route: String,
}

/// The machine a channel is opened to: its id (the prologue's) and its
/// Noise key.
struct Daemon<'a> {
    id: &'a str,
    noise: [u8; 32],
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Link({})", self.route)
    }
}

impl Link {
    /// A channel opened with control's word (aru-141): a fresh machine
    /// token from `token`, asked for only once the socket is there.
    fn connect(
        at: &Url,
        ws_url: &str,
        headers: &[(&str, &str)],
        daemon: &Daemon,
        token: &dyn Fn() -> anyhow::Result<String>,
        connect_timeout: Option<Duration>,
        route: String,
    ) -> anyhow::Result<Self> {
        use tungstenite::client::IntoClientRequest;
        let stream = at.connect(connect_timeout.or(Some(Duration::from_secs(10))))?;
        stream.set_timeout(Some(HANDSHAKE_TIMEOUT))?;
        let mut req = ws_url.into_client_request()?;
        for (k, v) in headers {
            req.headers_mut().insert(tungstenite::http::HeaderName::from_bytes(k.as_bytes())?, v.parse()?);
        }
        let (mut ws, _) = tungstenite::client(req, stream).map_err(|e| match e {
            tungstenite::HandshakeError::Failure(tungstenite::Error::Http(r)) => {
                let body = r.body().as_deref().map(String::from_utf8_lossy).unwrap_or_default();
                let said = serde_json::from_str::<Value>(&body)
                    .ok()
                    .and_then(|v| v["error"].as_str().map(String::from))
                    .unwrap_or_else(|| body.to_string());
                anyhow::anyhow!("{} {said}", r.status())
            }
            tungstenite::HandshakeError::Failure(e) => anyhow::Error::from(e).context("websocket handshake"),
            tungstenite::HandshakeError::Interrupted(_) => anyhow::anyhow!("websocket handshake interrupted"),
        })?;
        // Noise IK, the CLI the initiator, with a key made for this channel
        // alone and a machine token, asked for only now that the socket is
        // there, since the daemon takes each token once.
        let hello = TokenHello { machine_token: token()? }.encode();
        let (init, m1) = Initiator::start_with(&DeviceKeys::generate(), &daemon.noise, &prologue(daemon.id), &hello)?;
        ws.send(Message::Binary(m1.into()))?;
        let m2 = loop {
            match ws.read() {
                Ok(Message::Binary(b)) => break b,
                Ok(Message::Close(_)) => bail!("closed during the handshake"),
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    bail!("no answer to the handshake")
                }
                Err(e) => {
                    return Err(anyhow::Error::from(e).context("closed during the handshake"));
                }
            }
        };
        let (said, ch) = init.finish(&m2)?;
        if let Some(r) = Refusal::decode(&said) {
            return Err(Refused { code: r.refused, message: r.message }.into());
        }
        ws.get_ref().set_timeout(None)?;
        ws.get_mut().set_nonblocking(true)?;
        let (tx, rx) = mpsc::channel();
        let (wake, waker) = crate::wake::Wake::pair()?;
        std::thread::spawn(move || io(ws, ch, rx, wake));
        Ok(Self { out: Mutex::new(tx), waker, next: AtomicU32::new(1), route })
    }

    fn put(&self, o: Out) -> anyhow::Result<()> {
        self.out.lock().unwrap().send(o).map_err(|_| anyhow::anyhow!("the channel closed"))?;
        self.waker.wake();
        Ok(())
    }

    /// One request; its answer comes in one part, or in several when
    /// `stream` is set and the daemon has no end to it.
    fn request(
        &self,
        method: &str,
        path: &str,
        content_type: Option<String>,
        body: Vec<u8>,
        stream: bool,
    ) -> anyhow::Result<mpsc::Receiver<Part>> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        let head =
            RequestHead { method: method.into(), path: path.into(), content_type, stream, headers: Default::default() };
        self.put(Out::Send(Msg::Request { id, head, body }, Some(tx)))?;
        Ok(rx)
    }

    /// A connection the HTTP client can use as if it were a socket to the
    /// daemon: each request on it is carried over the channel, and a
    /// WebSocket to `/ws` is the channel's protocol messages.
    pub fn stream(self: &Arc<Self>) -> anyhow::Result<UnixStream> {
        let (ours, theirs) = pair()?;
        let link = self.clone();
        std::thread::spawn(move || {
            let _ = serve_one(&link, theirs);
        });
        Ok(ours)
    }
}

/// Two connected ends, for a request carried in this process.
#[cfg(unix)]
fn pair() -> std::io::Result<(UnixStream, UnixStream)> {
    UnixStream::pair()
}

/// Windows: a loopback TCP pair. Whoever connects first to the listener is
/// checked to be us (by its address) before it's used.
#[cfg(not(unix))]
fn pair() -> std::io::Result<(UnixStream, UnixStream)> {
    let l = std::net::TcpListener::bind("127.0.0.1:0")?;
    let ours = std::net::TcpStream::connect(l.local_addr()?)?;
    loop {
        let (theirs, from) = l.accept()?;
        if from == ours.local_addr()? {
            ours.set_nodelay(true)?;
            theirs.set_nodelay(true)?;
            return Ok((ours, theirs));
        }
    }
}

/// Read one HTTP/1.1 request from `s`, carry it, write its answer.
fn serve_one(link: &Link, s: UnixStream) -> anyhow::Result<()> {
    let mut r = BufReader::new(s.try_clone()?);
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut words = line.split_whitespace();
    let (method, path) = (words.next().unwrap_or("GET").to_owned(), words.next().unwrap_or("/").to_owned());
    let (mut len, mut ct, mut upgrade, mut key) = (0usize, None, false, None);
    loop {
        line.clear();
        r.read_line(&mut line)?;
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        let (k, v) = l.split_once(':').unwrap_or((l, ""));
        match k.trim().to_ascii_lowercase().as_str() {
            "content-length" => len = v.trim().parse().unwrap_or(0),
            "content-type" => ct = Some(v.trim().to_owned()),
            "upgrade" => upgrade = v.trim().eq_ignore_ascii_case("websocket"),
            "sec-websocket-key" => key = Some(v.trim().to_owned()),
            _ => {}
        }
    }
    let mut w = s;
    if upgrade {
        let early = r.buffer().to_vec();
        return match key {
            Some(key) if path == "/ws" => serve_ws(link, w, early, &key),
            _ => {
                let e = json!({"error": "only /ws goes through control as a WebSocket"}).to_string();
                write_head(&mut w, 404, Some("application/json"), &Default::default(), Some(e.len()))?;
                w.write_all(e.as_bytes())?;
                Ok(())
            }
        };
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body)?;
    let failed = |w: &mut UnixStream, e: String| -> anyhow::Result<()> {
        let e = json!({"error": e}).to_string();
        write_head(w, 502, Some("application/json"), &Default::default(), Some(e.len()))?;
        w.write_all(e.as_bytes())?;
        Ok(())
    };
    let parts = match link.request(&method, &path, ct, body, true) {
        Ok(p) => p,
        Err(e) => return failed(&mut w, format!("{e:#}")),
    };
    let Ok((status, ct, body, more, headers)) = parts.recv() else {
        return failed(&mut w, "the channel to the machine closed".into());
    };
    if !more {
        write_head(&mut w, status, ct.as_deref(), &headers, Some(body.len()))?;
        w.write_all(&body)?;
        w.flush()?;
        return Ok(());
    }
    // In parts as they come, chunked; a closed channel ends it unfinished.
    write_head(&mut w, status, ct.as_deref(), &headers, None)?;
    let chunk = |w: &mut UnixStream, b: &[u8]| -> std::io::Result<()> {
        if !b.is_empty() {
            write!(w, "{:x}\r\n", b.len())?;
            w.write_all(b)?;
            w.write_all(b"\r\n")?;
            w.flush()?;
        }
        Ok(())
    };
    chunk(&mut w, &body)?;
    while let Ok((_, _, body, more, _)) = parts.recv() {
        chunk(&mut w, &body)?;
        if !more {
            w.write_all(b"0\r\n\r\n")?;
            break;
        }
    }
    w.flush()?;
    Ok(())
}

/// A response head; chunked without a length.
fn write_head(
    w: &mut UnixStream,
    status: u16,
    ct: Option<&str>,
    headers: &std::collections::BTreeMap<String, String>,
    len: Option<usize>,
) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {status} X\r\nConnection: close\r\n");
    match len {
        Some(n) => head.push_str(&format!("Content-Length: {n}\r\n")),
        None => head.push_str("Transfer-Encoding: chunked\r\n"),
    }
    if let Some(ct) = ct {
        head.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    // The machine's words, so nothing that would end a line.
    for (k, v) in headers.iter().filter(|(k, v)| !k.contains(['\r', '\n', ':']) && !v.contains(['\r', '\n'])) {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    w.write_all(head.as_bytes())
}

/// `/ws` over the channel: the WebSocket's messages are the channel's
/// `T`/`B` messages, both ways, until either end closes.
fn serve_ws(link: &Link, mut s: UnixStream, early: Vec<u8>, key: &str) -> anyhow::Result<()> {
    use tungstenite::protocol::Role;
    let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
    write!(
        s,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    )?;
    let (tx, rx) = mpsc::channel();
    let (mut wake, waker) = crate::wake::Wake::pair()?;
    link.put(Out::Sink(tx, waker))?;
    s.set_nonblocking(true)?;
    let mut ws = WebSocket::from_partially_read(s, early, Role::Server, None);
    loop {
        let _ = wake.wait(Some(ws.get_ref()), Duration::from_millis(50));
        wake.drain();
        loop {
            let m = match rx.try_recv() {
                Ok(Msg::Text(t)) => Message::Text(t.into()),
                Ok(Msg::Binary(b)) => Message::Binary(b.into()),
                Ok(_) => continue,
                Err(mpsc::TryRecvError::Empty) => break,
                // The channel ended.
                Err(mpsc::TryRecvError::Disconnected) => {
                    let _ = ws.close(None);
                    let _ = ws.flush();
                    return Ok(());
                }
            };
            match ws.write(m) {
                Ok(()) => {}
                Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => {}
                Err(_) => return Ok(()),
            }
        }
        match ws.flush() {
            Ok(()) => {}
            Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => {}
            Err(_) => return Ok(()),
        }
        loop {
            match ws.read() {
                Ok(Message::Text(t)) => link.put(Out::Send(Msg::Text(t.to_string()), None))?,
                Ok(Message::Binary(b)) => link.put(Out::Send(Msg::Binary(b.to_vec()), None))?,
                Ok(Message::Close(_)) => return Ok(()),
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => return Ok(()),
            }
        }
    }
}

/// Where the daemon's protocol messages go.
enum Sink {
    /// No `/ws` yet: kept for it (`None` once there was too much).
    Early(Option<Vec<Msg>>, usize),
    To(mpsc::Sender<Msg>, crate::wake::Waker),
    /// Its `/ws` closed; the channel is one client, so there's no other.
    Gone,
}

impl Sink {
    fn take(&mut self, m: Msg) {
        match self {
            Sink::Early(Some(kept), n) => {
                *n += match &m {
                    Msg::Text(t) => t.len(),
                    Msg::Binary(b) => b.len(),
                    _ => 0,
                };
                kept.push(m);
                if *n > EARLY_MAX {
                    *self = Sink::Early(None, 0);
                }
            }
            Sink::Early(None, _) | Sink::Gone => {}
            Sink::To(tx, wake) => {
                if tx.send(m).is_ok() {
                    wake.wake();
                } else {
                    *self = Sink::Gone;
                }
            }
        }
    }

    /// The `/ws` arrived: what was kept goes first. A second `/ws`, or one
    /// after too much went unread, gets nothing and closes.
    fn attach(&mut self, tx: mpsc::Sender<Msg>, wake: crate::wake::Waker) {
        let Sink::Early(Some(kept), _) = std::mem::replace(self, Sink::Gone) else { return };
        for m in kept {
            let _ = tx.send(m);
        }
        wake.wake();
        *self = Sink::To(tx, wake);
    }
}

/// The socket's thread: until every `Link` handle is gone or the socket
/// closes.
fn io(mut ws: WebSocket<Box<dyn Stream>>, ch: Channel, rx: mpsc::Receiver<Out>, mut wake: crate::wake::Wake) {
    let mut waiting: HashMap<u32, Reply> = HashMap::new();
    let mut sink = Sink::Early(Some(Vec::new()), 0);
    'outer: loop {
        let _ = wake.wait(Some(ws.get_ref().as_ref()), Duration::from_millis(100));
        wake.drain();
        loop {
            match rx.try_recv() {
                Ok(Out::Sink(tx, wake)) => sink.attach(tx, wake),
                Ok(Out::Send(m, reply)) => {
                    if let (Msg::Request { id, .. }, Some(r)) = (&m, reply) {
                        waiting.insert(*id, r);
                    }
                    let Ok(wires) = ch.seal(&m) else { break 'outer };
                    for w in wires {
                        match ws.write(Message::Binary(w.into())) {
                            Ok(()) => {}
                            Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => {}
                            Err(_) => break 'outer,
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => break 'outer,
            }
        }
        match ws.flush() {
            Ok(()) => {}
            Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => {}
            Err(_) => break,
        }
        // Always read until there's nothing: TLS or tungstenite may hold a
        // whole message the poll above didn't see.
        loop {
            match ws.read() {
                Ok(Message::Binary(w)) => match ch.open(&w) {
                    Ok(Some(Msg::Response { id, head, body })) => {
                        let more = head.more;
                        let gone = match waiting.get(&id) {
                            Some(r) => r.send((head.status, head.content_type, body, more, head.headers)).is_err(),
                            None => false,
                        };
                        if !more || gone {
                            waiting.remove(&id);
                        }
                    }
                    Ok(Some(m @ (Msg::Text(_) | Msg::Binary(_)))) => sink.take(m),
                    Ok(_) => {}
                    Err(_) => break 'outer,
                },
                Ok(Message::Close(_)) => break 'outer,
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => break 'outer,
            }
        }
    }
    let _ = ws.close(None);
    let _ = ws.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M141: control's maintenance 503 is waited out, even for a POST, each
    /// try with the session's cookie; another 503 to a POST isn't sent again.
    #[test]
    fn a_maintenance_window_is_waited_out() {
        use std::net::TcpListener;
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let answers = ["503 Service Unavailable\r\nRetry-After: 0", "200 OK", "503 Service Unavailable"];
        let bodies = [r#"{"error":"down for maintenance","reason":"maintenance"}"#, r#"{"grants":[]}"#, "no upstream"];
        let server = std::thread::spawn(move || {
            let mut auths = Vec::new();
            for (head, body) in answers.iter().zip(bodies) {
                let (sock, _) = l.accept().unwrap();
                let mut r = BufReader::new(sock.try_clone().unwrap());
                let mut len = 0;
                loop {
                    let mut line = String::new();
                    r.read_line(&mut line).unwrap();
                    let lower = line.to_ascii_lowercase();
                    if let Some(v) = lower.strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                    if let Some(v) = lower.strip_prefix("cookie:") {
                        auths.push(v.trim().to_owned());
                    }
                    if line.trim().is_empty() {
                        break;
                    }
                }
                r.read_exact(&mut vec![0; len]).unwrap();
                let mut sock = sock;
                write!(sock, "HTTP/1.1 {head}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            }
            auths
        });
        let e = Enrolled::for_tests(url);
        let restore = json!({ "daemon": "d1", "power": "cloud.drive" });
        assert_eq!(e.api("POST", "/api/grants", Some(&restore)).unwrap(), json!({ "grants": [] }));
        let err = e.api("POST", "/api/grants", Some(&restore)).unwrap_err();
        assert!(format!("{err:#}").contains("no upstream"), "{err:#}");
        let auths = server.join().unwrap();
        assert_eq!(auths, vec!["ilg_session=test"; 3], "the plain 503 asked once");
    }

    /// A hosted machine is reached only through the relay: the CLI keeps
    /// no direct URL for it, whatever the directory says; a joined machine
    /// keeps its own.
    #[test]
    fn a_hosted_machine_has_no_direct_urls() {
        let joined = json!({ "id": "d1", "name": "geek", "urls": ["http://geek:7681"] });
        let m = listed(&joined).unwrap();
        assert_eq!((m.urls, m.hosted), (vec!["http://geek:7681".to_owned()], false));
        let hosted = json!({
            "id": "h1", "name": "hosted box", "urls": ["http://10.0.0.5:7681"],
            "hosted": { "cert": {}, "delegation": {}, "revocations": [] },
        });
        let m = listed(&hosted).unwrap();
        assert!(m.hosted);
        assert!(m.urls.is_empty(), "{:?}", m.urls);
        let m = listed(&json!({ "id": "d2", "name": "box", "urls": ["http://box:7681"], "hosted": null })).unwrap();
        assert!(!m.hosted && m.urls.len() == 1);
    }

    /// A CLI that signed in with a device key (`arugula login --device`,
    /// before #1007) isn't logged in: what needs control says to log in
    /// again. A session beside the old files is used, and logging out or in
    /// removes them.
    #[test]
    fn an_old_device_login_says_to_log_in_again() {
        let dir = std::env::temp_dir().join(format!("arugula-cli-old-device-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(Enrolled::load_in(&dir).unwrap().is_none(), "nothing saved: not logged in");
        let saved = json!({ "url": "https://control.example", "cert": {}, "trust": { "account": "a", "root": "r" } });
        fs::write(dir.join(OLD_STATE_FILE), saved.to_string()).unwrap();
        fs::write(dir.join(OLD_KEY_FILE), "k\n").unwrap();
        let err = Enrolled::load_in(&dir).err().expect("not logged in");
        let said = format!("{err:#}");
        assert!(said.contains("device key") && said.contains("`arugula login` again"), "{said}");
        // Its key alone says so too.
        fs::remove_file(dir.join(OLD_STATE_FILE)).unwrap();
        assert!(Enrolled::load_in(&dir).is_err());
        // A session beside it is the login.
        let session = json!({ "url": "https://control.example", "cookie": "ilg_session=s", "account": "acc" });
        fs::write(dir.join(SESSION_FILE), session.to_string()).unwrap();
        let e = Enrolled::load_in(&dir).unwrap().unwrap();
        assert_eq!((e.account(), e.cookie.as_str()), ("acc", "ilg_session=s"));
        assert!(remove_old_device_login(&dir).unwrap());
        assert!(!old_device_login(&dir) && !remove_old_device_login(&dir).unwrap());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plain_http_only_nearby() {
        for ok in ["127.0.0.1", "10.229.85.10", "192.168.1.2", "localhost", "::1"] {
            assert!(private_host(ok), "{ok}");
        }
        for no in ["control.arugula.io", "8.8.8.8"] {
            assert!(!private_host(no), "{no}");
        }
    }

    /// One HTTP request as a test's control reads it.
    struct Asked {
        method: String,
        path: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    }

    impl Asked {
        fn header(&self, name: &str) -> Option<&str> {
            self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
        }
    }

    /// A control of the test's own on `l`: each request in turn, answered by
    /// `answer` with a status, extra header lines and a body, until it says
    /// it's done (`None`).
    fn control(
        l: std::net::TcpListener,
        mut answer: impl FnMut(&Asked) -> Option<(u16, String, String)> + Send + 'static,
    ) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            for sock in l.incoming() {
                let sock = sock.unwrap();
                let mut r = BufReader::new(sock.try_clone().unwrap());
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                let mut words = line.split_whitespace();
                let (method, path) = (words.next().unwrap_or("").to_owned(), words.next().unwrap_or("").to_owned());
                let mut headers = Vec::new();
                loop {
                    line.clear();
                    r.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    let (k, v) = line.split_once(':').unwrap();
                    headers.push((k.trim().to_ascii_lowercase(), v.trim().to_owned()));
                }
                let len = headers.iter().find(|(k, _)| k == "content-length").map_or(0, |(_, v)| v.parse().unwrap());
                let mut body = vec![0; len];
                r.read_exact(&mut body).unwrap();
                let Some((status, extra, body)) = answer(&Asked { method, path, headers, body }) else { return };
                let mut sock = sock;
                write!(
                    sock,
                    "HTTP/1.1 {status} X\r\n{extra}Connection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        })
    }

    /// `arugula login` (aru-141): control's link, a browser's Allow that
    /// hands the grant to this CLI's loopback port (one for another sign-in
    /// is turned away first), and a session for the verifier only this CLI
    /// holds, a CLI's (#1018), swapped with no origin; then whose session
    /// it is. The ticket names the machine the CLI runs on (#1207).
    #[test]
    fn a_cli_signs_in_from_a_browser_with_its_own_verifier() {
        use sha2::{Digest, Sha256};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let at = url.clone();
        let ticket = "ab".repeat(16);
        let challenge = Arc::new(Mutex::new(String::new()));
        let server = control(l, move |a| {
            Some(match (a.method.as_str(), a.path.as_str()) {
                ("POST", "/auth/app") => {
                    let ask: Value = serde_json::from_slice(&a.body).unwrap();
                    assert_eq!(ask["name"], "Arugula CLI on test");
                    assert_eq!(ask["features"], json!(["no-code", "cli"]));
                    assert!(ask.get("device").is_none(), "no device keys: it isn't a device");
                    assert_eq!(ask["machine"], "m1", "the machine it runs on (#1207)");
                    *challenge.lock().unwrap() = ask["challenge"].as_str().unwrap().to_owned();
                    let port = ask["port"].as_u64().unwrap();
                    // The browser, once someone clicks Allow.
                    let mine = ticket.clone();
                    std::thread::spawn(move || {
                        let hand = |t: &str| {
                            let mut s = std::net::TcpStream::connect(("127.0.0.1", port as u16)).unwrap();
                            write!(s, "GET /arugula-signin?ticket={t}&grant=cafe HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
                            let mut got = String::new();
                            let _ = s.read_to_string(&mut got);
                            got
                        };
                        assert!(hand(&"cd".repeat(16)).starts_with("HTTP/1.1 404"), "another sign-in's grant");
                        assert!(hand(&mine).contains("Signed in."));
                    });
                    let link = format!("{at}/#app={ticket}");
                    let t = json!({ "ticket": ticket, "url": link, "expires_in_secs": 60, "kind": "cli" });
                    (200, String::new(), t.to_string())
                }
                ("POST", p) if p == format!("/auth/app/{ticket}/redeem") => {
                    assert_eq!(a.header("origin"), None, "the CLI, not control's page");
                    let b: Value = serde_json::from_slice(&a.body).unwrap();
                    assert_eq!(b["grant"], "cafe");
                    let v = b["verifier"].as_str().unwrap();
                    let sha: String = Sha256::digest(v.as_bytes()).iter().map(|x| format!("{x:02x}")).collect();
                    assert_eq!(sha, *challenge.lock().unwrap(), "the verifier the challenge was made from");
                    (204, "Set-Cookie: ilg_session=s3cret; Path=/; HttpOnly\r\n".into(), String::new())
                }
                ("GET", "/api/me") => {
                    assert_eq!(a.header("cookie"), Some("ilg_session=s3cret"));
                    assert!(a.header("x-arugula-auth").is_none());
                    let me = json!({ "account": "acc_me", "login": "me", "name": "Me" });
                    (200, String::new(), me.to_string())
                }
                other => panic!("unexpected {other:?}"),
            })
        });
        let mut shown = None;
        let s = sign_in(&url, "Arugula CLI on test", Some("m1"), |link, secs| shown = Some((link.to_owned(), secs)))
            .unwrap();
        assert_eq!(shown, Some((format!("{url}/#app={}", "ab".repeat(16)), 60)));
        assert_eq!((s.cookie.as_str(), s.account.as_str(), s.login.as_str()), ("ilg_session=s3cret", "acc_me", "me"));
        drop(server);
    }

    /// A control from before a CLI's own kind of session (#1018) answers
    /// with no `"kind": "cli"`: the CLI shows no link and asks nothing more,
    /// so it never holds the app's session (#1151), and says control needs
    /// updating.
    #[test]
    fn an_older_control_gets_no_sign_in_from_a_browser() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let at = url.clone();
        let server = control(l, move |a| {
            Some(match (a.method.as_str(), a.path.as_str()) {
                ("POST", "/auth/app") => {
                    let t = json!({ "ticket": "ab".repeat(16), "url": format!("{at}/#app=x"), "expires_in_secs": 60 });
                    (200, String::new(), t.to_string())
                }
                other => panic!("unexpected {other:?}"),
            })
        });
        let mut shown = false;
        let err = sign_in(&url, "Arugula CLI on test", None, |_, _| shown = true).err().unwrap();
        assert!(err.downcast_ref::<OlderControl>().is_some(), "{err:#}");
        assert!(format!("{err:#}").contains("needs updating"), "{err:#}");
        assert!(!shown, "no link to click");
        drop(server);
    }

    /// The grant in what the loopback port is asked, or in an address a
    /// person pastes: only for this sign-in's ticket, and only hex.
    #[test]
    fn a_grant_is_read_only_for_its_ticket() {
        let t = "ab12";
        assert_eq!(grant_in("/arugula-signin?ticket=ab12&grant=00ff", t).as_deref(), Some("00ff"));
        assert_eq!(
            grant_in("  http://127.0.0.1:5000/arugula-signin?grant=00ff&ticket=ab12 \n", t).as_deref(),
            Some("00ff")
        );
        assert_eq!(grant_in("/arugula-signin?ticket=ab12&grant=00ff HTTP/1.1", t).as_deref(), Some("00ff"));
        assert_eq!(grant_in("/arugula-signin?ticket=ffff&grant=00ff", t), None, "another sign-in's");
        assert_eq!(grant_in("/arugula-signin?ticket=ab12&grant=<script>", t), None);
        assert_eq!(grant_in("/arugula-signin?ticket=ab12&grant=", t), None);
        assert_eq!(grant_in("no address", t), None);
    }

    /// A signed-in CLI asks control with its session's cookie and control's
    /// origin, never a signature, and says how to sign in again once the
    /// session has ended, but not when control refuses a CLI's session on a
    /// page's route (#1018).
    #[test]
    fn a_session_asks_with_its_cookie() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let at = url.clone();
        let mut n = 0;
        let server = control(l, move |a| {
            n += 1;
            match n {
                1 => {
                    assert_eq!(a.header("cookie"), Some("ilg_session=s"));
                    assert_eq!(a.header("origin"), Some(at.as_str()));
                    assert!(a.header("x-arugula-auth").is_none());
                    Some((200, String::new(), r#"{"daemons":[]}"#.into()))
                }
                2 => Some((401, String::new(), r#"{"error":"sign in again"}"#.into())),
                3 => Some((
                    401,
                    String::new(),
                    r#"{"error":"this is for Arugula's page, in a browser","reason":"page_only"}"#.into(),
                )),
                _ => None,
            }
        });
        let e = Enrolled::for_tests_session(url, "ilg_session=s");
        assert_eq!(e.api("GET", "/api/directory", None).unwrap(), json!({ "daemons": [] }));
        let err = e.api("GET", "/api/directory", None).unwrap_err();
        assert!(format!("{err:#}").contains("`arugula login` again"), "{err:#}");
        // Refused as a CLI (#1018) isn't signed out: control's reason says so.
        let err = e.api("POST", "/api/devices", None).unwrap_err();
        assert!(format!("{err:#}").contains("for Arugula's page, in a browser"), "{err:#}");
        drop(server);
    }

    /// A token control made a viewer's because of how this CLI signed in
    /// (#1207) comes with what to do, which the CLI says; any other token,
    /// and a control from before, says nothing.
    #[test]
    fn a_limited_token_says_what_to_do() {
        let say = "run `arugula login`";
        assert_eq!(limited(&json!({ "token": "t", "limited": true, "say": say })).as_deref(), Some(say));
        assert!(limited(&json!({ "token": "t", "limited": true })).unwrap().contains("arugula login"));
        assert_eq!(limited(&json!({ "token": "t", "role": "owner" })), None);
        assert_eq!(limited(&json!({ "token": "t", "limited": false, "say": say })), None);
    }

    /// Control's or the machine's answer ends the routes tried; only the
    /// machine refusing the token itself asks for a new one.
    #[test]
    fn an_answer_ends_the_routes_tried() {
        let no = || anyhow::Error::from(NoToken { said: "x".into() });
        let refused = |code: &str| anyhow::Error::from(Refused { code: code.into(), message: "x".into() });
        assert!(answered(&no()) && answered(&refused("machine-token")));
        assert!(answered(&refused("malformed").context("can't reach geek")));
        assert!(!answered(&anyhow::anyhow!("timed out")));
        assert!(token_refused(&refused("machine-token")) && !token_refused(&refused("malformed")));
    }

    #[test]
    fn a_refused_token_is_tried_once_more_with_a_new_one() {
        let refused = || anyhow::Error::from(Refused { code: "machine-token".into(), message: "x".into() });
        let mut tries = 0;
        let r: anyhow::Result<()> = with_new_token(|| {
            tries += 1;
            if tries == 1 { Err(refused()) } else { Ok(()) }
        });
        assert!(r.is_ok() && tries == 2);
        // Only once more.
        let mut tries = 0;
        assert!(
            with_new_token::<()>(|| {
                tries += 1;
                Err(refused())
            })
            .is_err()
        );
        assert_eq!(tries, 2);
        // Anything else isn't tried again.
        let mut tries = 0;
        assert!(
            with_new_token::<()>(|| {
                tries += 1;
                Err(anyhow::anyhow!("timed out"))
            })
            .is_err()
        );
        assert_eq!(tries, 1);
    }

    /// Each entry's Noise key as control gives it (#994), else from the
    /// certificate beside it: a hosted machine's, or another account's.
    #[test]
    fn a_machines_noise_key_is_controls_word() {
        let key = "ab".repeat(32);
        let given = json!({ "id": "d1", "name": "geek", "noise": key });
        assert_eq!(listed(&given).unwrap().noise.as_deref(), Some(key.as_str()));
        let hosted = json!({ "id": "h1", "name": "box", "hosted": { "cert": { "noise": key } } });
        assert_eq!(listed(&hosted).unwrap().noise.as_deref(), Some(key.as_str()));
        let theirs = json!({
            "id": "d2", "name": "theirs", "account": "b",
            "chain": { "certs": [
                { "device": "other", "kind": "daemon", "noise": "00".repeat(32) },
                { "device": "d2", "kind": "browser", "noise": "11".repeat(32) },
                { "device": "d2", "kind": "daemon", "noise": key },
            ] },
        });
        assert_eq!(listed(&theirs).unwrap().noise.as_deref(), Some(key.as_str()));
        let own = json!({ "id": "d3", "name": "mine" });
        assert_eq!(listed(&own).unwrap().noise, None, "from /api/devices when it's opened");
        assert_eq!(noise_key(&key), Some([0xab; 32]));
        assert_eq!(noise_key("abc"), None);
        assert_eq!(noise_key(&"zz".repeat(32)), None);
    }
}
