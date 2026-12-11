//! Which service runs this machine's daemon (#322), for the desktop app's
//! *Daemon* menu and `arugula status`: the app's own launch agent, the
//! launch agent or LaunchDaemon `arugulad install` wrote, its systemd
//! user unit, its scheduled task on Windows, or none.
//!
//! Unlike the rest of this crate it looks at the machine (the service
//! files, `launchctl print`, `systemctl --user`), so the app and the CLI
//! say the same. Starting and stopping is the app's (`crates/desktop`).

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The desktop app's bundle identifier (`tauri.conf.json`), and its
/// launch agent (macOS, `crates/desktop/src/service.rs`), named after it as
/// is the agent's plist in the bundle (`crates/desktop/macos`), whose
/// names a test checks against these.
pub const APP_ID: &str = "io.arugula.desktop";
pub const APP_LABEL: &str = "io.arugula.desktop.daemon";
/// The app: `Arugula.app`, or `illogical.app`, which is where an app
/// from 0.25 or before still is after it updates: Tauri's updater
/// replaces the bundle in place, keeping its name. In /Applications or
/// ~/Applications: the agent runs the daemon in whichever bundle
/// registered it (`BundleProgram`, #177).
pub const APP_BUNDLES: [&str; 2] = ["Arugula.app", "illogical.app"];
/// Its plist inside the app, and the daemon it runs, for the app in
/// /Applications.
pub const APP_PLIST: &str = "/Applications/Arugula.app/Contents/Library/LaunchAgents/io.arugula.desktop.daemon.plist";
pub const APP_PROGRAM: &str = "/Applications/Arugula.app/Contents/MacOS/arugulad";
/// The app's identifier before the rename, #505: its settings are
/// still under on a Mac that had it (`crates/desktop/src/settings.rs`).
pub const OLD_APP_ID: &str = "wtf.widgets.illogical";
/// `arugulad install`'s launchd label, and its systemd unit.
pub const LABEL: &str = "arugulad";
pub const UNIT: &str = "arugulad.service";

/// macOS: where the desktop app puts the newest daemon release on a first
/// install (#2156), in a folder the app owns rather than `~/.local/bin`.
/// The bundle's daemon hands on to it only when it's signed by the bundle's
/// own team ([`signed_by_team`], `arugulad`'s `hand_on`).
pub fn fetched_daemon(home: &Path) -> PathBuf {
    home.join("Library/Application Support/Arugula/daemon/arugulad")
}

/// macOS: the Developer ID team that signed `exe` (`TeamIdentifier`), or
/// none: unsigned, ad-hoc, or not a Mac.
pub fn team_of(exe: &Path) -> Option<String> {
    let out = Command::new("codesign").arg("-dv").arg(exe).stdin(Stdio::null()).output().ok()?;
    // codesign -d writes what it found to stderr.
    String::from_utf8_lossy(&out.stderr)
        .lines()
        .find_map(|l| l.strip_prefix("TeamIdentifier="))
        .map(str::trim)
        .filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map(str::to_owned)
}

/// macOS: `exe` carries a valid signature from a Developer ID certificate,
/// chained to Apple, of `team`.
pub fn signed_by_team(exe: &Path, team: &str) -> bool {
    if team.is_empty() || !team.bytes().all(|b| b.is_ascii_alphanumeric()) || !exe.is_file() {
        return false;
    }
    Command::new("codesign")
        .args(["--verify", "--strict", "-R"])
        .arg(developer_id_of(team))
        .arg(exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// The code requirement for a Developer ID Application signature of
/// `team`: Apple's anchor, the Developer ID intermediate, a Developer ID
/// leaf, the team.
fn developer_id_of(team: &str) -> String {
    format!(
        "=anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] and \
         certificate leaf[field.1.2.840.113635.100.6.1.13] and certificate leaf[subject.OU] = \"{team}\""
    )
}

/// The app's plist and the daemon it carries, in the app that's in
/// /Applications or ~/Applications under either name ([`APP_BUNDLES`]);
/// [`APP_PLIST`] and [`APP_PROGRAM`] when there is none.
pub fn app_paths() -> (PathBuf, PathBuf) {
    app_paths_in(Path::new("/"), home().as_deref())
}

fn app_paths_in(root: &Path, home: Option<&Path>) -> (PathBuf, PathBuf) {
    let plist = |b: &Path| b.join(format!("Contents/Library/LaunchAgents/{APP_LABEL}.plist"));
    let dirs = std::iter::once(root.join("Applications")).chain(home.map(|h| h.join("Applications")));
    match dirs.flat_map(|d| APP_BUNDLES.map(|b| d.join(b))).find(|b| plist(b).is_file()) {
        Some(bundle) => (plist(&bundle), bundle.join("Contents/MacOS/arugulad")),
        None => {
            let at = |p: &str| root.join(p.trim_start_matches('/'));
            (at(APP_PLIST), at(APP_PROGRAM))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The app's launch agent, registered through SMAppService.
    AppAgent,
    /// `arugulad install`'s launch agent (`~/Library/LaunchAgents`).
    Agent,
    /// `arugulad install --system`'s LaunchDaemon, which runs as the
    /// user from boot (stopping and starting it needs an administrator).
    LaunchDaemon,
    /// `arugulad install`'s systemd user unit.
    Systemd,
    /// `arugulad install`'s scheduled task (Windows).
    Task,
}

/// A service set up to run the daemon here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub kind: Kind,
    /// What its manager calls it: a launchd service target
    /// (`gui/501/arugulad`), the unit or the task.
    pub target: String,
    /// Its plist or unit file.
    pub file: PathBuf,
    /// Its manager says it's running.
    pub running: bool,
    /// launchd has it loaded (a stopped agent is unloaded until it's
    /// started again or the next login). Always true elsewhere.
    pub loaded: bool,
}

impl Service {
    /// What runs it, in words: "the app's launch agent
    /// (io.arugula.desktop.daemon)".
    pub fn name(&self) -> String {
        // The label, unit or task: the target's last part.
        let label = self.target.rsplit('/').next().unwrap_or(&self.target);
        match self.kind {
            Kind::AppAgent => format!("the app's launch agent ({label})"),
            Kind::Agent => format!("arugulad install's launch agent ({label})"),
            Kind::LaunchDaemon => format!("arugulad install's LaunchDaemon ({})", self.target),
            Kind::Systemd => format!("the systemd user unit {label}"),
            Kind::Task => format!("the scheduled task {label}"),
        }
    }

    /// The daemon binary it runs: the plist's program, or the unit's
    /// `ExecStart` (`%h` is the home directory).
    pub fn program(&self) -> Option<PathBuf> {
        if self.kind == Kind::AppAgent {
            return Some(app_paths().1);
        }
        program_in(&std::fs::read_to_string(&self.file).ok()?, home().as_deref())
    }
}

/// The program a plist or unit names.
pub fn program_in(text: &str, home: Option<&Path>) -> Option<PathBuf> {
    if let Some(exec) = text.lines().find_map(|l| l.trim().strip_prefix("ExecStart=")) {
        let first = exec.split_whitespace().next()?;
        let h = home.map(|h| h.display().to_string()).unwrap_or_default();
        return Some(first.replace("%h", &h).into());
    }
    let key = ["<key>Program</key>", "<key>ProgramArguments</key>"].into_iter().find_map(|k| text.find(k))?;
    let rest = &text[key..];
    let s = &rest[rest.find("<string>")? + "<string>".len()..];
    let v = &s[..s.find("</string>")?];
    Some(v.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&").into())
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// The service set up to run the daemon here, running or not, if any. One
/// that's running comes first: a Mac can have the app's agent and an
/// older `arugulad install` agent both.
pub fn find() -> Option<Service> {
    let mut found = candidates();
    found.sort_by_key(|s| !s.running);
    found.into_iter().next()
}

#[cfg(target_os = "macos")]
fn candidates() -> Vec<Service> {
    let mut out = Vec::new();
    let Some(uid) = uid() else { return out };
    let gui = format!("gui/{uid}");
    let user = format!("user/{uid}");
    // The app's agent: loaded, or not (stopped) while it's the one the
    // app would register (no `arugulad install` plist).
    let app = launchd(&format!("{gui}/{APP_LABEL}"));
    let file = |p: PathBuf| p.is_file().then_some(p);
    let agent_plist = home().and_then(|h| file(h.join(format!("Library/LaunchAgents/{LABEL}.plist"))));
    let user_name = std::env::var("USER").unwrap_or_default();
    let daemon_plist = PathBuf::from(format!("/Library/LaunchDaemons/{LABEL}.{user_name}.plist"));
    let scripted = agent_plist.as_ref().is_some_and(|p| p.is_file()) || daemon_plist.is_file();
    let app_plist = app_paths().0;
    if app.is_some() || (!scripted && app_plist.is_file()) {
        out.push(Service {
            kind: Kind::AppAgent,
            target: format!("{gui}/{APP_LABEL}"),
            file: app_plist,
            running: app == Some(true),
            loaded: app.is_some(),
        });
    }
    if daemon_plist.is_file() {
        let target = format!("system/{LABEL}.{user_name}");
        let state = launchd(&target);
        out.push(Service {
            kind: Kind::LaunchDaemon,
            target,
            file: daemon_plist,
            running: state == Some(true),
            loaded: state.is_some(),
        });
    }
    if let Some(plist) = agent_plist.filter(|p| p.is_file()) {
        // Loaded in the GUI domain, or the background one (no GUI login).
        let (target, state) = [&gui, &user]
            .into_iter()
            .map(|d| format!("{d}/{LABEL}"))
            .map(|t| {
                let s = launchd(&t);
                (t, s)
            })
            .find(|(_, s)| s.is_some())
            .unwrap_or((format!("{gui}/{LABEL}"), None));
        out.push(Service {
            kind: Kind::Agent,
            target,
            file: plist,
            running: state == Some(true),
            loaded: state.is_some(),
        });
    }
    out
}

#[cfg(all(unix, not(target_os = "macos")))]
fn candidates() -> Vec<Service> {
    let Some(dir) = home().map(|h| h.join(".config/systemd/user")) else { return Vec::new() };
    let unit = dir.join(UNIT);
    if !unit.is_file() {
        return Vec::new();
    }
    let running = quiet(Command::new("systemctl").args(["--user", "is-active", "--quiet", UNIT]));
    vec![Service { kind: Kind::Systemd, target: UNIT.into(), file: unit, running, loaded: true }]
}

#[cfg(windows)]
fn candidates() -> Vec<Service> {
    let out = Command::new("schtasks").args(["/Query", "/TN", LABEL, "/FO", "LIST"]).output();
    let Some(out) = out.ok().filter(|o| o.status.success()) else { return Vec::new() };
    let running = String::from_utf8_lossy(&out.stdout).contains("Running");
    vec![Service { kind: Kind::Task, target: LABEL.into(), file: PathBuf::new(), running, loaded: true }]
}

/// This user's id, for launchd's domains.
pub fn uid() -> Option<u32> {
    let out = Command::new("id").arg("-u").output().ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

/// What launchd says of `target`: not loaded (`None`), loaded and running,
/// or loaded and not running.
pub fn launchd(target: &str) -> Option<bool> {
    let out = Command::new("launchctl").args(["print", target]).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).contains("state = running"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn quiet(cmd: &mut Command) -> bool {
    cmd.stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// Where the daemon's log is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Log {
    File(PathBuf),
    /// systemd's journal: the command that shows it.
    Journal(String),
}

impl std::fmt::Display for Log {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Log::File(p) => write!(f, "{}", p.display()),
            Log::Journal(cmd) => write!(f, "`{cmd}`"),
        }
    }
}

/// The daemon's log: `~/Library/Logs/arugulad.log` on macOS (every
/// service there writes it), the journal on Linux, the state directory's
/// `arugulad.log` on Windows.
pub fn log() -> Option<Log> {
    if cfg!(target_os = "macos") {
        return home().map(|h| Log::File(h.join("Library/Logs/arugulad.log")));
    }
    if cfg!(windows) {
        return Some(Log::File(crate::dirs::default_state_dir()?.join("arugulad.log")));
    }
    Some(Log::Journal(format!("journalctl --user -u {UNIT} -e")))
}

/// How the daemon here is doing, in one line: what the app's *Daemon*
/// menu and `arugula status` say. `version` is what the daemon said of
/// itself (`None`: it didn't answer).
pub fn line(version: Option<&str>, service: Option<&Service>) -> String {
    let v = version.map(|v| format!("arugulad {v}, ")).unwrap_or_default();
    match (version.is_some(), service) {
        (true, Some(s)) if s.running => format!("{v}running as {}", s.name()),
        (true, Some(s)) => format!("{v}running, not as a service ({} is stopped)", s.name()),
        (true, None) => format!("{v}running, not as a service"),
        (false, Some(s)) if s.running => format!("Not answering, though {} is running", s.name()),
        (false, Some(s)) => format!("Stopped ({})", s.name()),
        (false, None) => "Not running, and not set up as a service".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against real binaries: `ARUGULA_TEST_SIGNED` a Developer ID one (an
    /// app's `Contents/MacOS/arugulad`), `ARUGULA_TEST_ADHOC` an ad-hoc one.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "needs ARUGULA_TEST_SIGNED and ARUGULA_TEST_ADHOC"]
    fn tells_our_signature_from_others() {
        let signed = PathBuf::from(std::env::var_os("ARUGULA_TEST_SIGNED").unwrap());
        let adhoc = PathBuf::from(std::env::var_os("ARUGULA_TEST_ADHOC").unwrap());
        let team = team_of(&signed).expect("a team");
        assert!(signed_by_team(&signed, &team));
        assert!(!signed_by_team(&signed, "AAAAAAAAAA"));
        assert_eq!(team_of(&adhoc), None);
        assert!(!signed_by_team(&adhoc, &team));
        assert!(!signed_by_team(&signed, "X\" or 1"));
        assert!(!signed_by_team(Path::new("/nonexistent"), &team));
    }

    fn svc(kind: Kind, running: bool) -> Service {
        let target = match kind {
            Kind::Systemd => UNIT.to_owned(),
            Kind::AppAgent => format!("gui/501/{APP_LABEL}"),
            _ => "gui/501/arugulad".to_owned(),
        };
        Service { kind, target, file: PathBuf::new(), running, loaded: running }
    }

    #[test]
    fn the_line_says_version_state_and_service() {
        assert_eq!(
            line(Some("0.21.0"), Some(&svc(Kind::AppAgent, true))),
            "arugulad 0.21.0, running as the app's launch agent (io.arugula.desktop.daemon)"
        );
        assert_eq!(
            line(Some("0.21.0"), Some(&svc(Kind::Agent, false))),
            "arugulad 0.21.0, running, not as a service (arugulad install's launch agent (arugulad) is stopped)"
        );
        assert_eq!(line(Some("0.21.0"), None), "arugulad 0.21.0, running, not as a service");
        assert_eq!(line(None, Some(&svc(Kind::Systemd, false))), "Stopped (the systemd user unit arugulad.service)");
        assert_eq!(line(None, None), "Not running, and not set up as a service");
    }

    #[test]
    fn the_program_comes_from_the_plist_or_the_unit() {
        let unit = "[Service]\nType=notify\nExecStart=%h/.local/bin/arugulad --listen 0.0.0.0:7681\n";
        assert_eq!(program_in(unit, Some(Path::new("/home/me"))), Some("/home/me/.local/bin/arugulad".into()));
        let plist = "<key>Label</key>\n<string>arugulad</string>\n<key>ProgramArguments</key>\n<array>\n    \
                     <string>/Users/me/.local/bin/arugulad</string>\n    <string>--headless</string>\n</array>";
        assert_eq!(program_in(plist, None), Some("/Users/me/.local/bin/arugulad".into()));
        assert_eq!(program_in("nothing", None), None);
    }

    #[test]
    fn the_agent_is_named_after_the_app() {
        assert_eq!(APP_LABEL, format!("{APP_ID}.daemon"));
        let app = format!("/Applications/{}/", APP_BUNDLES[0]);
        assert!(APP_PLIST.starts_with(&app) && APP_PLIST.ends_with(&format!("/{APP_LABEL}.plist")));
        assert!(APP_PROGRAM.starts_with(&app));
    }

    /// #505: the app under its new name, or still under its old one after
    /// an update in place; in /Applications or ~/Applications (#177).
    #[test]
    fn the_app_is_found_under_either_name() {
        let root = std::env::temp_dir().join(format!("arugula-app-paths-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("Users/me");
        let paths = || app_paths_in(&root, Some(&home));
        let at = |p: &str| root.join(p.trim_start_matches('/'));
        let put = |p: PathBuf| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        };
        let plist = |b: &Path| b.join(format!("Contents/Library/LaunchAgents/{APP_LABEL}.plist"));
        let program = |b: &Path| b.join("Contents/MacOS/arugulad");
        assert_eq!(paths(), (at(APP_PLIST), at(APP_PROGRAM)));
        // The app from before the rename, not yet updated, isn't this one.
        put(at("/Applications/illogical.app/Contents/Library/LaunchAgents/wtf.widgets.illogical.daemon.plist"));
        assert_eq!(paths(), (at(APP_PLIST), at(APP_PROGRAM)));
        // In ~/Applications.
        let mine = home.join("Applications").join(APP_BUNDLES[0]);
        put(plist(&mine));
        assert_eq!(paths(), (plist(&mine), program(&mine)));
        // Updated in place: the old bundle, the new app; /Applications first.
        let old = at("/Applications").join(APP_BUNDLES[1]);
        put(plist(&old));
        assert_eq!(paths(), (plist(&old), program(&old)));
        // Arugula.app comes first.
        put(at(APP_PLIST));
        assert_eq!(paths(), (at(APP_PLIST), at(APP_PROGRAM)));
        let _ = std::fs::remove_dir_all(&root);
    }
}
