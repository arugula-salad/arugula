//! A first install runs the newest daemon, not the one the app carries
//! (#2156).
//!
//! The app carries the arugulad that was the newest release when the app
//! was cut (`scripts/release sidecars`), and daemon releases come several
//! a day while the app's come when `crates/desktop` changes. So a fresh
//! download started a daemon days old: a first screen from before the
//! latest release, and an Update straight away.
//!
//! On a machine with no arugulad installed, then, while the setup page is
//! up, the app gets the newest release first, as `arugulad update` does
//! (`selfupdate.rs`): this platform's archive, checked against the
//! release's `SHA256SUMS`, which must be signed with the release key.
//!
//! - On a Mac its `arugulad` must also carry a Developer ID signature of
//!   the app's own team, notarized, as the bundled copy does (#1293,
//!   #1303). It goes in a folder the app owns
//!   (`service::fetched_daemon`, in Application Support), quarantine and
//!   all: nothing here touches `xattr`. The app's launch agent starts the
//!   bundled daemon, which hands on to it after checking the same
//!   signature (`hand_on`). An app that isn't signed itself (a build of
//!   your own) runs no download.
//! - Elsewhere its `arugulad` and `arugula` go into `~/.local/bin`, where
//!   `arugulad install` puts them, and that copy is the one installed.
//!
//! This installs; it never updates. A daemon that's there updates itself
//! (#391, #392). Anything that fails or takes too long (offline, a slow
//! line, a release without its signature) leaves the bundled daemon to
//! install, which offers its own update once it runs.
//! `ARUGULA_NO_DAEMON_UPGRADE` turns it off (the app's tests).

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

use sha2::{Digest, Sha256};
use ureq::ResponseExt as _;

/// Where `releases/latest` is: the daemon's releases (the app's are
/// `app-v*`, never marked latest).
const LATEST: &str = "https://github.com/arugula-salad/arugula/releases/latest";
const RELEASES: &str = "https://github.com/arugula-salad/arugula/releases";
/// All of it, past which the bundled daemon goes in instead. A release's
/// archive is about 40 MB.
const BUDGET: Duration = Duration::from_secs(60);
/// No archive is this big.
const MAX_BYTES: u64 = 256 * 1024 * 1024;

/// This platform's build in a daemon release, as the release workflow
/// names it.
fn target() -> Option<&'static str> {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("aarch64-apple-darwin")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("x86_64-apple-darwin")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("x86_64-unknown-linux-musl")
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Some("aarch64-unknown-linux-musl")
    } else {
        // Windows: the installer's task runs the copy it puts in place.
        None
    }
}

/// Where the newest release goes, and whose signature its daemon needs.
struct Place {
    dir: PathBuf,
    names: &'static [&'static str],
    /// The Developer ID team (macOS).
    team: Option<String>,
}

fn place(home: &Path) -> Result<Place, String> {
    if cfg!(target_os = "macos") {
        let dir = arugula_proto::service::fetched_daemon(home).parent().ok_or("no folder for it")?.to_owned();
        let team = crate::bundled("arugulad")
            .and_then(|b| arugula_proto::service::team_of(&b))
            .ok_or("this app isn't signed with a Developer ID, so it runs no download")?;
        Ok(Place { dir, names: &["arugulad"], team: Some(team) })
    } else {
        Ok(Place { dir: home.join(".local/bin"), names: &["arugula", "arugulad"], team: None })
    }
}

/// Before a first install: the newest release in its place, when it's
/// newer than the one this app carries. Says what it did, or why not, on
/// stderr (the app's log); never fails the install.
pub fn before_first_install() {
    if std::env::var_os("ARUGULA_NO_DAEMON_UPGRADE").is_some() {
        return;
    }
    let (Some(target), Some(bundled), Some(home)) =
        (target(), crate::compat::bundled_version(), std::env::var_os("HOME").map(PathBuf::from))
    else {
        return;
    };
    let until = Instant::now() + BUDGET;
    match place(&home).and_then(|p| fetch(target, &bundled, &p, until)) {
        Ok(Some(v)) => {
            eprintln!("arugula: a first install: arugulad {v}, the newest release, not the bundled {bundled}")
        }
        Ok(None) => eprintln!("arugula: a first install: the bundled arugulad {bundled} is the newest release"),
        Err(e) => {
            eprintln!("arugula: a first install: the bundled arugulad {bundled}, since the newest didn't come: {e}")
        }
    }
}

/// The newest release's version, when it's newer than `bundled`, put in
/// its place; `None` when the bundled one is as new.
fn fetch(target: &str, bundled: &str, place: &Place, until: Instant) -> Result<Option<String>, String> {
    let latest = latest(until)?;
    if !crate::compat::older_than(bundled, &latest) {
        return Ok(None);
    }
    let stem = format!("arugula-{latest}-{target}");
    let name = format!("{stem}.tar.gz");
    let url = |f: &str| format!("{RELEASES}/download/v{latest}/{f}");
    let sums = get(&url("SHA256SUMS"), until)?;
    let sig = get(&url(arugula_proto::release_sums::SIG_FILE), until)
        .map_err(|e| format!("release v{latest}'s SHA256SUMS isn't signed ({e}): not installing it"))?;
    arugula_proto::release_sums::verify(&sums, &sig)
        .map_err(|e| format!("release v{latest}: {e}: not installing it"))?;
    let want = sum_for(&String::from_utf8_lossy(&sums), &name)
        .ok_or_else(|| format!("{name} isn't in release v{latest}'s SHA256SUMS"))?;
    let bytes = get(&url(&name), until)?;
    let got = hex(&Sha256::digest(&bytes));
    if got != want {
        return Err(format!("{name} doesn't match release v{latest}'s SHA256SUMS: not installing it"));
    }

    let dir = std::env::temp_dir().join(format!("arugula-first-install-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let r = unpack_into(&bytes, &name, &dir, &stem, &latest, place);
    let _ = std::fs::remove_dir_all(&dir);
    r.map(|()| Some(latest))
}

/// Unpack the archive in `dir`, check its daemon (our team's, when the
/// place wants one; then that it says it's `version`), and put its binaries
/// in place: each by a rename, so nothing there is ever half written.
fn unpack_into(bytes: &[u8], name: &str, dir: &Path, stem: &str, version: &str, place: &Place) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let archive = dir.join(name);
    std::fs::write(&archive, bytes).map_err(|e| format!("{}: {e}", archive.display()))?;
    let out = Command::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(dir)
        .output()
        .map_err(|e| format!("unpacking {name}: {e}"))?;
    if !out.status.success() {
        return Err(format!("unpacking {name}: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let unpacked = dir.join(stem);
    // Nothing from it runs, not even for its version, unless it's ours.
    if let Some(team) = &place.team
        && !arugula_proto::service::signed_by_team(&unpacked.join("arugulad"), team)
    {
        return Err(format!(
            "release v{version}'s arugulad isn't signed by this app's team ({team}): not installing it"
        ));
    }
    let says = version_of(&unpacked.join("arugulad"));
    if says.as_deref() != Some(version) {
        return Err(format!(
            "the release's arugulad says it's {}, not {version}",
            says.as_deref().unwrap_or("nothing")
        ));
    }
    let bin = &place.dir;
    std::fs::create_dir_all(bin).map_err(|e| format!("{}: {e}", bin.display()))?;
    // The CLI first: a daemon in place is what says the install is done.
    for &name in place.names {
        let src = unpacked.join(name);
        if !src.is_file() {
            continue;
        }
        let part = bin.join(format!(".{name}.part"));
        std::fs::copy(&src, &part).map_err(|e| format!("{}: {e}", part.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755));
        }
        let dst = bin.join(name);
        std::fs::rename(&part, &dst).map_err(|e| format!("{}: {e}", dst.display()))?;
    }
    Ok(())
}

/// `arugulad --version` says `arugulad 0.70.297`.
fn version_of(exe: &Path) -> Option<String> {
    let out = Command::new(exe).arg("--version").output().ok()?;
    out.status.success().then_some(())?;
    String::from_utf8_lossy(&out.stdout).split_whitespace().nth(1).map(str::to_owned)
}

fn agent(until: Instant) -> Result<ureq::Agent, String> {
    let left = until.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()).ok_or("out of time")?;
    Ok(ureq::Agent::config_builder().timeout_global(Some(left)).user_agent("arugula").build().into())
}

fn get(url: &str, until: Instant) -> Result<Vec<u8>, String> {
    let mut res = agent(until)?.get(url).call().map_err(|e| format!("downloading {url}: {e}"))?;
    res.body_mut().with_config().limit(MAX_BYTES).read_to_vec().map_err(|e| format!("downloading {url}: {e}"))
}

/// The version `releases/latest` lands on (`…/releases/tag/v0.70.297`).
fn latest(until: Instant) -> Result<String, String> {
    let res = agent(until)?.get(LATEST).call().map_err(|e| format!("asking {LATEST}: {e}"))?;
    let at = res.get_uri().to_string();
    tag_of(&at).ok_or_else(|| format!("{LATEST} went to {at}, not a release"))
}

/// `…/releases/tag/v0.70.297` → `0.70.297`.
fn tag_of(url: &str) -> Option<String> {
    let tag = url.split_once("/tag/")?.1.trim_end_matches('/');
    let v = tag.strip_prefix('v')?;
    let numbers: Vec<&str> = v.split('.').collect();
    (numbers.len() == 3 && numbers.iter().all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
        .then(|| v.to_owned())
}

/// The sum for `name` in a `SHA256SUMS`.
fn sum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (sum, file) = l.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| sum.to_ascii_lowercase())
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_release_it_lands_on() {
        assert_eq!(
            tag_of("https://github.com/arugula-salad/arugula/releases/tag/v0.70.297").as_deref(),
            Some("0.70.297")
        );
        // The app's own tags are never the daemon's latest.
        assert_eq!(tag_of("https://github.com/arugula-salad/arugula/releases/tag/app-v0.33.1"), None);
        assert_eq!(tag_of("https://github.com/arugula-salad/arugula/releases"), None);
        assert_eq!(tag_of("https://github.com/arugula-salad/arugula/releases/tag/v1.2"), None);
    }

    #[test]
    fn finds_the_archives_sum() {
        let sums =
            "AB12  arugula-0.70.297-aarch64-apple-darwin.tar.gz\ncd34 *arugula-0.70.297-x86_64-apple-darwin.tar.gz\n";
        assert_eq!(sum_for(sums, "arugula-0.70.297-aarch64-apple-darwin.tar.gz").as_deref(), Some("ab12"));
        assert_eq!(sum_for(sums, "arugula-0.70.297-x86_64-apple-darwin.tar.gz").as_deref(), Some("cd34"));
        assert_eq!(sum_for(sums, "arugula-0.70.297-x86_64-unknown-linux-musl.tar.gz"), None);
    }

    #[test]
    fn hex_is_lowercase_pairs() {
        assert_eq!(hex(&[0x00, 0xab, 0x7f]), "00ab7f");
    }

    /// The real thing, from GitHub: `cargo test -- --ignored newest`.
    #[test]
    #[ignore = "downloads the newest release"]
    fn installs_the_newest_release() {
        let bin = std::env::temp_dir().join(format!("arugula-newest-test-{}", std::process::id()));
        let place = Place { dir: bin.clone(), names: &["arugula", "arugulad"], team: None };
        let got = fetch(target().unwrap(), "0.0.1", &place, Instant::now() + BUDGET).unwrap().unwrap();
        assert_eq!(version_of(&bin.join("arugulad")).as_deref(), Some(got.as_str()));
        assert!(bin.join("arugula").is_file());
        // As new as the newest: nothing to get.
        assert_eq!(fetch(target().unwrap(), &got, &place, Instant::now() + BUDGET), Ok(None));
        let _ = std::fs::remove_dir_all(&bin);
    }

    /// On a Mac, a release whose daemon isn't the team's is never put in
    /// place (nor run); one that is, is.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "downloads the newest release"]
    fn a_mac_takes_only_the_teams_daemon() {
        let team = "HNDPMQPF22";
        let bin = std::env::temp_dir().join(format!("arugula-newest-team-{}", std::process::id()));
        let place = Place { dir: bin.clone(), names: &["arugulad"], team: Some(team.into()) };
        match fetch(target().unwrap(), "0.0.1", &place, Instant::now() + BUDGET) {
            Ok(_) => assert!(arugula_proto::service::signed_by_team(&bin.join("arugulad"), team)),
            Err(e) => {
                assert!(e.contains("isn't signed by this app's team"), "{e}");
                assert!(!bin.join("arugulad").exists());
            }
        }
        let _ = std::fs::remove_dir_all(&bin);
    }
}
