//! The daemon updates itself, when asked (#391).
//!
//! `POST /api/update/apply` (the web notice's Update now, for owners) and
//! `arugulad update` do what install.sh does: download this platform's
//! archive from the release, check it against the release's `SHA256SUMS`,
//! whose signature (`SHA256SUMS.sig`) must be the release key's
//! (`arugula_proto::release_sums`), unpack it, and run the new `arugulad install`. That copies the
//! binaries into place, keeps the flags the last install wrote, and
//! restarts the service with the panes kept (the systemd FD store, pane
//! shims on macOS, pane hosts on Windows). Anything that fails before the
//! restart leaves the running daemon as it was, and says why.
//!
//! From the daemon, the new install runs outside the service, since the
//! restart stops what runs in it: in its own transient unit
//! (`systemd-run`) on Linux, in its own session on macOS, broken away from
//! the task's job on Windows.
//!
//! The button is only for a service this can update without asking anyone
//! else: the one `arugulad install` set up (install.sh, the desktop
//! app), run as the user. Homebrew updates with brew; a `--system` service
//! needs sudo or an administrator; a daemon run by hand or from a build
//! isn't a service. Those keep the notice with their command.
//!
//! macOS's app runs the daemon in its bundle, as its launch agent. That
//! copy can't be replaced without breaking the app's signature, so an
//! update goes into `~/.local/bin` and the bundle's copy hands on to it
//! when it's newer and signed by the app's own team (`hand_on`).

use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use anyhow::{Context, anyhow, bail, ensure};
use arugula_proto::release_sums;
use axum::{Json, Router, http::StatusCode, routing::post};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tracing::{info, warn};

/// The macOS app's launch agent (crates/desktop/macos).
const APP_AGENT: &str = arugula_proto::service::APP_LABEL;
/// How long a download may take.
const DOWNLOAD: Duration = Duration::from_secs(10 * 60);
/// After the new install says it's done, this daemon should be gone.
const GONE: Duration = Duration::from_secs(30);

/// This platform's build in a release, as the release workflow names it.
fn target() -> Option<&'static str> {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("x86_64-unknown-linux-musl")
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Some("aarch64-unknown-linux-musl")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("aarch64-apple-darwin")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("x86_64-apple-darwin")
    } else if cfg!(all(windows, target_arch = "x86_64")) {
        Some("x86_64-pc-windows-msvc")
    } else {
        None
    }
}

/// `arugula-0.24.0-x86_64-unknown-linux-musl`, the archive's name
/// without its extension (and the folder in it).
fn stem(version: &str) -> Option<String> {
    Some(format!("arugula-{version}-{}", target()?))
}

const EXT: &str = if cfg!(windows) { "zip" } else { "tar.gz" };
const EXE: &str = if cfg!(windows) { "arugulad.exe" } else { "arugulad" };

/// The daemon in an unpacked release: `arugula-…/arugulad`.
fn daemon_in(dir: &Path, version: &str) -> Option<PathBuf> {
    Some(dir.join(stem(version)?).join(EXE)).filter(|p| p.is_file())
}

/// `…/releases/latest` → `…/releases`, where the downloads are.
pub fn releases(latest_url: &str) -> String {
    latest_url.trim_end_matches('/').trim_end_matches("/latest").to_owned()
}

/// The line for `name` in a `SHA256SUMS`.
fn sum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (sum, file) = l.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| sum.to_ascii_lowercase())
    })
}

async fn get(client: &reqwest::Client, url: &str) -> anyhow::Result<Vec<u8>> {
    let res = client.get(url).send().await.with_context(|| format!("downloading {url}"))?;
    ensure!(res.status().is_success(), "downloading {url}: {}", res.status());
    Ok(res.bytes().await.with_context(|| format!("downloading {url}"))?.to_vec())
}

fn client() -> anyhow::Result<reqwest::Client> {
    Ok(crate::roots::http().timeout(DOWNLOAD).user_agent("arugula").build()?)
}

/// Download release `version` into `into`, check it against the release's
/// `SHA256SUMS`, signed by the release key, and unpack it: the new
/// `arugulad`. Nothing is unpacked from an archive whose sum doesn't match,
/// or from a release whose sums aren't signed.
pub async fn fetch(releases: &str, version: &str, into: &Path) -> anyhow::Result<PathBuf> {
    fetch_signed_by(&release_sums::public_key(), releases, version, into).await
}

/// [`fetch`], with sums signed by `key`.
async fn fetch_signed_by(key: &[u8; 32], releases: &str, version: &str, into: &Path) -> anyhow::Result<PathBuf> {
    let stem = stem(version).context("there's no release build for this platform")?;
    let name = format!("{stem}.{EXT}");
    let url = |f: &str| format!("{releases}/download/v{version}/{f}");
    let client = client()?;
    let sums = get(&client, &url("SHA256SUMS")).await?;
    let sig = get(&client, &url(release_sums::SIG_FILE))
        .await
        .with_context(|| format!("release v{version}'s SHA256SUMS isn't signed: not installing it"))?;
    release_sums::verify_with(key, &sums, &sig).map_err(|e| anyhow!("release v{version}: {e}: not installing it"))?;
    let want = sum_for(&String::from_utf8_lossy(&sums), &name)
        .with_context(|| format!("{name} isn't in release v{version}'s SHA256SUMS"))?;
    let bytes = get(&client, &url(&name)).await?;
    let got = hex::encode(Sha256::digest(&bytes));
    ensure!(
        got == want,
        "{name} doesn't match release v{version}'s SHA256SUMS (it's {got}, not {want}): not installing it"
    );

    let _ = std::fs::remove_dir_all(into);
    std::fs::create_dir_all(into)?;
    let archive = into.join(&name);
    std::fs::write(&archive, &bytes)?;
    unpack(&archive, into)?;
    let exe = daemon_in(into, version).unwrap_or_else(|| into.join(&stem).join(EXE));
    let says = version_of(&exe).with_context(|| format!("{} doesn't run", exe.display()))?;
    ensure!(says == version, "{} says it's {says}, not {version}", exe.display());
    Ok(exe)
}

/// Unpack with what the platform has: tar, or on Windows, PowerShell's
/// Expand-Archive (as install.ps1 does; the release's zip has `\` paths).
fn unpack(archive: &Path, into: &Path) -> anyhow::Result<()> {
    let out = if cfg!(windows) {
        expand_archive(archive, into).output()
    } else {
        Command::new("tar").arg("-xzf").arg(archive).arg("-C").arg(into).output()
    }
    .context("unpacking the release")?;
    ensure!(out.status.success(), "unpacking {}: {}", archive.display(), String::from_utf8_lossy(&out.stderr).trim());
    Ok(())
}

/// Windows PowerShell 5.1's Expand-Archive. Without `PSModulePath`, which
/// a daemon or shell started from PowerShell 7 hands down pointing at 7's
/// modules, 5.1 builds its own and finds `Microsoft.PowerShell.Archive`.
fn expand_archive(archive: &Path, into: &Path) -> Command {
    let q = |p: &Path| p.display().to_string().replace('\'', "''");
    let mut c = Command::new("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!("Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force", q(archive), q(into)))
        .env_remove("PSModulePath");
    c
}

/// `arugulad --version` says `arugulad 0.24.0`.
pub fn version_of(bin: &Path) -> Option<String> {
    // Not into a log file: the app's agent sets ARUGULA_LOG_FILE, and
    // `hand_on` asks before main takes it out of the environment.
    let out = Command::new(bin).arg("--version").env_remove("ARUGULA_LOG_FILE").output().ok()?;
    out.status.success().then_some(())?;
    String::from_utf8_lossy(&out.stdout).split_whitespace().nth(1).map(str::to_owned)
}

/// How this daemon is kept running, where it's one this can restart as
/// the user.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Service {
    /// `arugulad install`'s systemd user unit.
    Systemd,
    /// `arugulad install`'s launch agent (macOS).
    LaunchAgent,
    /// The macOS app's launch agent.
    AppAgent,
    /// `arugulad install`'s logon task (Windows).
    Task,
}

fn service() -> Option<Service> {
    if cfg!(target_os = "linux") {
        // systemd sets INVOCATION_ID for what it starts; the unit is the one
        // `install` wrote.
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let unit = home.join(".config/systemd/user").join(arugula_proto::service::UNIT).is_file();
        let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
        let ours = home.join(".local/bin/arugulad").canonicalize().ok().as_ref() == Some(&exe);
        (std::env::var_os("INVOCATION_ID").is_some() && unit && ours).then_some(Service::Systemd)
    } else if cfg!(target_os = "macos") {
        // launchd names the job it started. A `--system` LaunchDaemon is
        // `arugulad.USER`: that one needs sudo.
        match std::env::var("XPC_SERVICE_NAME").ok()?.as_str() {
            "arugulad" => Some(Service::LaunchAgent),
            APP_AGENT => Some(Service::AppAgent),
            _ => None,
        }
    } else if cfg!(windows) {
        windows_task().then_some(Service::Task)
    } else {
        None
    }
}

/// Windows: this is the installed copy, run by the logon task (not the
/// `--system` one at boot, which needs an administrator to change).
#[cfg(windows)]
fn windows_task() -> bool {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    let exe = std::env::current_exe().ok().and_then(|e| e.canonicalize().ok());
    let installed = exe.is_some() && local.join(r"Programs\arugula\arugulad.exe").canonicalize().ok() == exe;
    installed
        && Command::new("schtasks")
            .args(["/Query", "/TN", arugula_proto::service::LABEL, "/XML"])
            .output()
            .is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains("<LogonTrigger>"))
}

#[cfg(not(windows))]
fn windows_task() -> bool {
    false
}

/// Why the button isn't offered here, if it isn't. Asked once: none of
/// it changes while the daemon runs.
pub fn refusal() -> Option<&'static str> {
    static WHY: OnceLock<Option<&'static str>> = OnceLock::new();
    *WHY.get_or_init(|| {
        if target().is_none() {
            return Some("there's no release build for this platform");
        }
        if !crate::update::updates_itself() {
            return Some("this install updates another way (see the command)");
        }
        if service().is_none() {
            return Some("this daemon isn't the service `arugulad install` set up for you");
        }
        None
    })
}

/// Where an update is up to, for the web notice.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Applying {
    /// The version going in.
    pub to: String,
    /// `downloading`, `installing`, `restarting`, or `failed`.
    pub stage: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

static APPLYING: Mutex<Option<Applying>> = Mutex::new(None);

pub fn applying() -> Option<Applying> {
    APPLYING.lock().unwrap().clone()
}

fn stage(to: &str, stage: &'static str, error: Option<String>) {
    *APPLYING.lock().unwrap() = Some(Applying { to: to.to_owned(), stage, error });
}

/// Start updating to `to`, in the background.
fn start(to: String, releases: String, state_dir: PathBuf) -> Result<Applying, (StatusCode, String)> {
    {
        let mut a = APPLYING.lock().unwrap();
        if let Some(a) = a.as_ref().filter(|a| a.stage != "failed") {
            return Ok(a.clone());
        }
        *a = Some(Applying { to: to.clone(), stage: "downloading", error: None });
    }
    info!(to = %to, "updating Arugula");
    crate::task::spawn(async move {
        let dir = state_dir.join("update");
        let exe = match fetch(&releases, &to, &dir).await {
            Ok(exe) => exe,
            Err(e) => {
                warn!(error = %format!("{e:#}"), "update failed");
                return stage(&to, "failed", Some(format!("{e:#}")));
            }
        };
        stage(&to, "installing", None);
        let log = state_dir.join("update.log");
        // A thread of its own, not spawn_blocking: the runtime's shutdown
        // waits for those, and the install waits for this daemon to exit.
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(hand_off(&exe, &log));
        });
        let ran = rx.await;
        let why = match ran {
            Ok(Ok(())) => {
                // The install restarted the service, so this should be gone
                // by now.
                stage(&to, "restarting", None);
                tokio::time::sleep(GONE).await;
                "the new daemon was installed, but this one wasn't restarted onto it".to_owned()
            }
            Ok(Err(e)) => format!("{e:#}"),
            Err(e) => e.to_string(),
        };
        warn!(error = %why, "update failed");
        stage(&to, "failed", Some(why));
    });
    Ok(applying().unwrap_or(Applying { to: String::new(), stage: "downloading", error: None }))
}

/// Run the new `arugulad install` outside this service, and wait for it.
/// It restarts the service, which ends this daemon; if it ends first
/// instead, it failed (or didn't restart anything), and says why in `log`.
fn hand_off(exe: &Path, log: &Path) -> anyhow::Result<()> {
    let out = std::fs::File::create(log).with_context(|| format!("creating {}", log.display()))?;
    let mut cmd = outside(exe);
    cmd.stdin(std::process::Stdio::null()).stdout(out.try_clone()?).stderr(out);
    let status = spawn(&mut cmd)?.wait()?;
    if status.success() {
        return Ok(());
    }
    let said = std::fs::read_to_string(log).unwrap_or_default();
    let tail: Vec<&str> = said.lines().rev().take(8).collect();
    let tail: Vec<&str> = tail.into_iter().rev().collect();
    bail!("{} install failed ({status}): {}", exe.display(), tail.join("\n"))
}

/// `exe install`, set to run where the service's restart won't stop it.
fn outside(exe: &Path) -> Command {
    if cfg!(target_os = "linux") {
        let mut c = Command::new("systemd-run");
        let unit = format!("arugulad-update-{}", crate::store::now_ms());
        c.args(["--user", "--collect", "--quiet", "--wait", "--pipe", "--unit", &unit, "--"]).arg(exe).arg("install");
        return c;
    }
    let mut c = Command::new(exe);
    c.arg("install");
    // launchd stops the job's process group: this goes in its own session.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid is async-signal-safe.
        unsafe {
            c.pre_exec(|| {
                nix::unistd::setsid()?;
                Ok(())
            });
        }
    }
    c
}

/// Windows: out of the task's job, which `schtasks /End` ends whole.
/// Task Scheduler's job refuses breakaway (Access denied, on Windows 11),
/// and inside it the install still finishes: the daemon stops when asked,
/// which ends the task before the install's `/End` has anything to end.
#[cfg(windows)]
fn spawn(cmd: &mut Command) -> anyhow::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::{
        CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW,
    };
    let flags = CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP;
    match cmd.creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB).spawn() {
        Ok(c) => Ok(c),
        Err(e) => {
            info!(error = %e, "update: can't leave the task's job; running the install inside it");
            Ok(cmd.creation_flags(flags).spawn()?)
        }
    }
}

#[cfg(not(windows))]
fn spawn(cmd: &mut Command) -> anyhow::Result<std::process::Child> {
    Ok(cmd.spawn()?)
}

/// `POST /api/update/apply`: owners only (the default for /api).
async fn apply() -> Result<Json<Applying>, (StatusCode, String)> {
    if let Some(why) = refusal() {
        return Err((StatusCode::CONFLICT, format!("can't update from here: {why}")));
    }
    let to = crate::update::newer_release().ok_or((StatusCode::CONFLICT, "this is the latest release".into()))?;
    let dir = crate::update::state_dir().ok_or((StatusCode::CONFLICT, "the update check isn't set up".into()))?;
    start(to, releases(&crate::update::url()), dir).map(Json)
}

pub fn routes() -> Router<Arc<crate::server::App>> {
    Router::new().route("/api/update/apply", post(apply))
}

/// `arugulad update`: ask, then do the same from a terminal. The new
/// `install` runs here, in the foreground, so its output (and any
/// question it asks, like sudo's for a `--system` service) is the user's.
pub fn cli(yes: bool, latest_url: &str) -> anyhow::Result<()> {
    if let Some(command) = crate::update::other_command() {
        bail!("this install updates with: {command}");
    }
    let rt = tokio::runtime::Runtime::new()?;
    let latest = rt.block_on(crate::update::latest_once(latest_url))?;
    let current = arugula_core::version::get();
    if !crate::update::newer(&latest, current) {
        println!("Arugula {current} is the latest release.");
        return Ok(());
    }
    println!("Arugula {latest} is out; this is {current}. Panes keep running while the daemon restarts.");
    if !yes && !ask("Update now? [y/N] ")? {
        println!("Not updated.");
        return Ok(());
    }
    let dir = std::env::temp_dir().join(format!("arugula-update-{}", std::process::id()));
    let exe = rt.block_on(fetch(&releases(latest_url), &latest, &dir))?;
    println!("checked {latest} against the release's signed SHA256SUMS; installing it");
    let status = Command::new(&exe).arg("install").status().with_context(|| format!("running {}", exe.display()))?;
    let _ = std::fs::remove_dir_all(&dir);
    ensure!(status.success(), "{} install failed ({status})", exe.display());
    Ok(())
}

fn ask(question: &str) -> anyhow::Result<bool> {
    use std::io::Write;
    print!("{question}");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(matches!(line.trim(), "y" | "Y" | "yes"))
}

/// macOS: the app's launch agent runs the `arugulad` in the app's
/// bundle. When a newer one is in `~/.local/bin` (an update put it there)
/// or where the app put the newest release on a first install
/// (`service::fetched_daemon`, #2156), run the newest of them instead (same
/// arguments, same environment). Either only when it's signed by this
/// bundle's own team, as the release's are: the app's agent runs nothing
/// else, not even for its `--version`. Called first thing, before anything
/// else starts.
#[cfg(target_os = "macos")]
pub fn hand_on() {
    use std::os::unix::process::CommandExt;
    if !std::env::var("XPC_SERVICE_NAME").is_ok_and(|l| l == APP_AGENT) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return };
    if !exe.ends_with("Contents/MacOS/arugulad") {
        return;
    }
    let team = arugula_proto::service::team_of(&exe);
    let Some(newer) = handed_on_to(arugula_core::version::get(), team.as_deref(), &home) else { return };
    let err = Command::new(&newer).args(std::env::args_os().skip(1)).exec();
    eprintln!("arugulad: running the newer {} failed ({err}); carrying on with this one", newer.display());
}

/// What a bundle's daemon at `current`, signed by `team`, hands on to:
/// the newest newer one of `~/.local/bin`'s and the app's download, each
/// counting only when it's `team`'s (none: never). `None`: itself.
#[cfg(target_os = "macos")]
fn handed_on_to(current: &str, team: Option<&str>, home: &Path) -> Option<PathBuf> {
    let found = [home.join(".local/bin/arugulad"), arugula_proto::service::fetched_daemon(home)];
    let ours = found.into_iter().filter(|p| p.is_file()).filter(|p| match team {
        Some(team) if arugula_proto::service::signed_by_team(p, team) => true,
        _ => {
            eprintln!("arugulad: not running {}: it isn't signed by this app's team", p.display());
            false
        }
    });
    newest(current, ours.filter_map(|p| version_of(&p).map(|v| (p, v)))).map(|(p, _)| p)
}

/// The newest of `found` that's newer than `current`, this daemon's.
#[cfg(any(target_os = "macos", test))]
fn newest(current: &str, found: impl Iterator<Item = (PathBuf, String)>) -> Option<(PathBuf, String)> {
    found.filter(|(_, v)| crate::update::newer(v, current)).fold(None, |best: Option<(PathBuf, String)>, (p, v)| {
        match best {
            Some((_, ref b)) if !crate::update::newer(&v, b) => best,
            _ => Some((p, v)),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The app's download or `~/.local/bin`'s daemon, ad-hoc signed or not
    /// signed at all, never runs (not even for its `--version`): the
    /// bundled daemon carries on.
    #[cfg(target_os = "macos")]
    #[test]
    fn an_unsigned_download_never_runs() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("arugulad-hand-on-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = &dir;
        let fetched = arugula_proto::service::fetched_daemon(home);
        std::fs::create_dir_all(fetched.parent().unwrap()).unwrap();
        let ran = home.join("ran");
        let script = format!("#!/bin/sh\ntouch '{}'\necho arugulad 999.0.0\n", ran.display());
        let put = |at: &Path| {
            std::fs::write(at, &script).unwrap();
            std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        // Not signed at all.
        put(&fetched);
        assert_eq!(handed_on_to("1.0.0", Some("HNDPMQPF22"), home), None);
        assert_eq!(handed_on_to("1.0.0", None, home), None);
        // An ad-hoc signed Mach-O, as the release's tarballs carry today.
        std::fs::copy("/usr/bin/true", &fetched).unwrap();
        let signed = Command::new("codesign").args(["-s", "-", "-f"]).arg(&fetched).output().unwrap();
        assert!(signed.status.success(), "{}", String::from_utf8_lossy(&signed.stderr));
        assert_eq!(arugula_proto::service::team_of(&fetched), None);
        assert_eq!(handed_on_to("1.0.0", Some("HNDPMQPF22"), home), None);
        assert!(!ran.exists(), "the download ran");
        // The same goes for ~/.local/bin's, where any of the user's
        // programs can write.
        std::fs::remove_file(&fetched).unwrap();
        let local = home.join(".local/bin/arugulad");
        std::fs::create_dir_all(local.parent().unwrap()).unwrap();
        put(&local);
        assert_eq!(handed_on_to("1.0.0", Some("HNDPMQPF22"), home), None);
        assert_eq!(handed_on_to("1.0.0", None, home), None);
        std::fs::copy("/usr/bin/true", &local).unwrap();
        let signed = Command::new("codesign").args(["-s", "-", "-f"]).arg(&local).output().unwrap();
        assert!(signed.status.success(), "{}", String::from_utf8_lossy(&signed.stderr));
        assert_eq!(handed_on_to("1.0.0", Some("HNDPMQPF22"), home), None);
        assert!(!ran.exists(), "~/.local/bin's ran");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hands_on_to_the_newest_of_the_newer_ones() {
        let at = |p: &str, v: &str| (PathBuf::from(p), v.to_owned());
        let now = "1.2.3";
        assert_eq!(newest(now, [at("/old", "1.2.2"), at("/same", now)].into_iter()), None);
        assert_eq!(
            newest(now, [at("/local", "999.0.1"), at("/fetched", "999.0.3"), at("/mid", "999.0.2")].into_iter()),
            Some(at("/fetched", "999.0.3"))
        );
        assert_eq!(
            newest(now, [at("/local", "999.1.0"), at("/fetched", "999.0.9")].into_iter()),
            Some(at("/local", "999.1.0"))
        );
    }

    #[test]
    fn finds_the_downloads() {
        assert_eq!(
            releases("https://github.com/arugula-salad/arugula/releases/latest"),
            "https://github.com/arugula-salad/arugula/releases"
        );
        assert_eq!(releases("http://127.0.0.1:9/releases/latest/"), "http://127.0.0.1:9/releases");
    }

    /// Arugula #128: PowerShell 7's `PSModulePath` stops 5.1 loading
    /// Expand-Archive.
    #[test]
    fn expand_archive_drops_ps_module_path() {
        let c = expand_archive(Path::new("a.zip"), Path::new("out"));
        assert_eq!(c.get_program(), "powershell");
        assert!(c.get_envs().any(|(k, v)| k == "PSModulePath" && v.is_none()));
    }

    #[test]
    fn reads_sha256sums() {
        let sums = "AB12  arugula-1.0.0-x.tar.gz\ncd34 *arugula-1.0.0-y.zip\n";
        assert_eq!(sum_for(sums, "arugula-1.0.0-x.tar.gz").as_deref(), Some("ab12"));
        assert_eq!(sum_for(sums, "arugula-1.0.0-y.zip").as_deref(), Some("cd34"));
        assert_eq!(sum_for(sums, "arugula-1.0.0-x.tar"), None);
    }

    /// A fresh directory for one test.
    #[cfg(unix)]
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("arugula-selfupdate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// How a fake release signs its `SHA256SUMS`.
    #[cfg(unix)]
    #[derive(Clone, Copy, PartialEq)]
    enum Signed {
        /// With [`test_key`].
        Yes,
        /// With another key.
        ByAnother,
        /// No `SHA256SUMS.sig`.
        No,
    }

    #[cfg(unix)]
    fn test_key(seed: u8) -> ed25519_dalek::SigningKey {
        ed25519_dalek::SigningKey::from_bytes(&[seed; 32])
    }

    /// A fake release on loopback: `SHA256SUMS`, its signature, and this
    /// platform's archive, holding an `arugulad` that says it's `version`.
    #[cfg(unix)]
    async fn fake_release(name: &str, version: &str, sums_lie: bool) -> String {
        fake_signed_release(name, version, sums_lie, Signed::Yes).await
    }

    #[cfg(unix)]
    async fn fake_signed_release(name: &str, version: &str, sums_lie: bool, signed: Signed) -> String {
        use axum::routing::get;
        use base64::Engine as _;
        use ed25519_dalek::Signer as _;
        let tmp = scratch(&format!("{name}-release"));
        let stem = stem(version).unwrap();
        std::fs::create_dir_all(tmp.join(&stem)).unwrap();
        let exe = tmp.join(&stem).join(EXE);
        std::fs::write(&exe, format!("#!/bin/sh\necho arugulad {version}\n")).unwrap();
        crate::perm::set(&exe, 0o755).unwrap();
        let name = format!("{stem}.tar.gz");
        let mut tar = Command::new("tar");
        tar.arg("-czf").arg(tmp.join(&name)).arg("-C").arg(&tmp).arg(&stem);
        assert!(tar.status().unwrap().success());
        let archive = std::fs::read(tmp.join(&name)).unwrap();
        let sum = if sums_lie { "0".repeat(64) } else { hex::encode(Sha256::digest(&archive)) };
        let sums = format!("{sum}  {name}\n");
        let by = test_key(if signed == Signed::ByAnother { 2 } else { 1 });
        let sig = base64::engine::general_purpose::STANDARD.encode(by.sign(sums.as_bytes()).to_bytes()) + "\n";
        let mut app = Router::new()
            .route(&format!("/releases/download/v{version}/SHA256SUMS"), get(move || async move { sums }))
            .route(&format!("/releases/download/v{version}/{name}"), get(move || async move { archive }));
        if signed != Signed::No {
            app = app.route(&format!("/releases/download/v{version}/SHA256SUMS.sig"), get(move || async move { sig }));
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        crate::task::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}/releases")
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn fetches_and_checks_a_release() {
        let releases = fake_release("ok", "9.9.9", false).await;
        let into = scratch("ok");
        let exe = fetch_signed_by(&test_key(1).verifying_key().to_bytes(), &releases, "9.9.9", &into).await.unwrap();
        assert_eq!(version_of(&exe).as_deref(), Some("9.9.9"));
    }

    /// Sums signed by another key, or not signed at all, aren't trusted:
    /// nothing is unpacked, whatever they say.
    #[cfg(unix)]
    #[tokio::test]
    async fn refuses_sums_the_release_key_didnt_sign() {
        let key = test_key(1).verifying_key().to_bytes();
        for (case, signed) in [("other-key", Signed::ByAnother), ("unsigned", Signed::No)] {
            let releases = fake_signed_release(case, "9.9.9", false, signed).await;
            let into = scratch(case);
            let err = format!("{:#}", fetch_signed_by(&key, &releases, "9.9.9", &into).await.unwrap_err());
            assert!(err.contains("not installing it"), "{case}: {err}");
            assert!(!into.join(stem("9.9.9").unwrap()).exists(), "{case}: unpacked a release whose sums aren't signed");
        }
        // And the real key refuses the test key's signature.
        let releases = fake_release("real-key", "9.9.9", false).await;
        let into = scratch("real-key");
        let err = format!("{:#}", fetch(&releases, "9.9.9", &into).await.unwrap_err());
        assert!(err.contains("isn't signed by the release key"), "{err}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn refuses_a_bad_checksum() {
        let releases = fake_release("bad", "9.9.9", true).await;
        let into = scratch("bad");
        let err = fetch_signed_by(&test_key(1).verifying_key().to_bytes(), &releases, "9.9.9", &into)
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("doesn't match"), "{err}");
        assert!(!into.join(stem("9.9.9").unwrap()).exists(), "unpacked a bad archive");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn says_when_the_release_is_missing() {
        let releases = fake_release("missing", "9.9.9", false).await;
        let into = scratch("missing");
        let err = format!("{:#}", fetch(&releases, "9.9.8", &into).await.unwrap_err());
        assert!(err.contains("404"), "{err}");
    }
}
