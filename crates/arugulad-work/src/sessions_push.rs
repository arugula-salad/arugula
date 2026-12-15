//! A session's push (M259, S42 q2): at the end of a turn that left commits,
//! the box pushes the session's branch, `arugula/<8 hex>-<slug>`, and no
//! other ref.
//!
//! The session's checkout is its user's, and its agent controls everything
//! in it, `.git/config` and hooks included. So the daemon never runs git
//! there as itself, nor pushes from it:
//! 1. The session user writes a git bundle of exactly its one ref, in its
//!    own checkout, as itself (what it planted runs as it, harming
//!    nothing).
//! 2. The daemon reads the bundle's bytes (as the session user) into a
//!    file of its own, and `git bundle list-heads` must name that one ref
//!    and nothing else.
//! 3. It fetches the bundle into a bare repository of its own, which the
//!    agent never touches, and pushes from there with one explicit refspec,
//!    `refs/heads/B:refs/heads/B`, where B was checked first against the
//!    session's own branch ([`may_push`]): `main` and other sessions'
//!    branches are refused before git runs. Its git runs with no hooks
//!    (`core.hooksPath=/dev/null`), no system or global config, and none of
//!    the agent's.
//! 4. The token comes from control for this push alone (`WORK_SESSION_PUSH`:
//!    the session's repo, `contents: write`, never `workflows`: aru-115,
//!    amended 2026-11-10), reaches git
//!    through a credential helper reading one process's environment (never
//!    a file, never argv), and is revoked once the push is done.
//!
//! **Workflow files.** Without `workflows`, GitHub refuses a push that
//! creates or changes a file under `.github/workflows/`. So a turn whose
//! commits change one isn't pushed: the box says so before it asks for a
//! token ([`changes_ci`]), and a refusal GitHub gives anyway (a branch
//! that began before the default branch changed its workflows: GitHub
//! compares a new branch's tree with the default branch's) is said plainly
//! too ([`CI_BEHIND`]), for the thread.
//!
//! The push goes to `https://github.com/<owner>/<name>.git`, the session's
//! repo on GitHub (tests name another base, `ARUGULA_GITHUB_GIT`), never to
//! a URL from the workspace's spec or the checkout. A push that isn't a
//! fast-forward is refused by GitHub, and the turn says it didn't push.
//!
//! **A linked repo no box has** (Fleet 6) is cloned at the session's start
//! ([`clone_linked`]): shallow, from the same place, by this daemon's own
//! git, with a token control mints for that clone (`WORK_SESSION_PUSH` with
//! `clone`: `contents: read` alone), revoked once it's cloned. Its
//! checkout is shallow, so its bundle carries the boundary's commits
//! without their parents: the daemon's repo is told which they are (the
//! checkout's `shallow` list, [`shallow_of`]), or its fetch would refuse
//! the bundle as incomplete.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use arugula_control_wire::work::{PushAsk, PushGiven, WORK_SESSION_PUSH};
use tracing::{info, warn};

use super::{AgentSessionLedger, AsUser, good_branch};
use crate::server::App;

/// The most a whole push may take: the platform marks a session whose box
/// says nothing for a minute unresponsive.
const PUSH_MAX: Duration = Duration::from_secs(45);
/// How often a push under way looks whether its session ended.
const ENDED_EVERY: Duration = Duration::from_millis(250);
/// The biggest bundle taken.
const BUNDLE_MAX: usize = 512 * 1024 * 1024;

/// The credential helper git asks: the token from its own environment.
const HELPER: &str =
    "!f() { test \"$1\" = get || exit 0; echo username=x-access-token; echo \"password=$ARUGULA_PUSH_TOKEN\"; }; f";

/// Where GitHub's workflow files are.
pub const WORKFLOWS: &str = ".github/workflows";

/// What GitHub says refusing a push that changes a workflow file without
/// `workflows`.
const GITHUB_CI_REFUSAL: &str = "without `workflows` permission";

/// Why a branch GitHub refused for its workflow files wasn't pushed, when
/// its own commits don't change any: it began before the default branch
/// changed them.
pub const CI_BEHIND: &str = "GitHub refused it: this branch's workflow files (.github/workflows/) differ from the \
                             default branch's, and a session's push can't change workflow files. The default \
                             branch's workflows changed after this session began; ask again in a new session, \
                             which starts from the default branch as it is now";

/// Why a turn whose commits change a workflow file isn't pushed, from the
/// names `git diff --name-only` gave for [`WORKFLOWS`]: `None` when it
/// changes none.
pub fn changes_ci(names: &str) -> Option<String> {
    let files: Vec<&str> = names.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if files.is_empty() {
        return None;
    }
    let shown: Vec<String> = files.iter().take(5).map(|f| super::super::printable(f)).collect();
    let more = if files.len() > 5 { format!(" and {} more", files.len() - 5) } else { String::new() };
    Some(format!(
        "its commits change GitHub workflow files ({}{more}), and a session's push can't change workflow files. \
         Take those changes out of its commits and say in its answer what should change, for someone who can push it",
        shown.join(", ")
    ))
}

/// Whether session `session`, whose own branch is `own`, may push
/// `branch`: its own, exactly, and a session's branch by its shape.
pub fn may_push(session: &str, own: &str, branch: &str) -> bool {
    branch == own && good_branch(session, branch)
}

/// The one head a bundle's `git bundle list-heads` names, if that's
/// `refs/heads/<branch>` and nothing else: its commit.
pub fn only_head(listing: &str, branch: &str) -> Option<String> {
    let want = format!("refs/heads/{branch}");
    let lines: Vec<&str> = listing.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let [line] = lines.as_slice() else { return None };
    let (sha, name) = line.split_once(' ')?;
    (name == want && sha.len() >= 40 && sha.bytes().all(|b| b.is_ascii_hexdigit())).then(|| sha.to_owned())
}

/// Where the session's repo is pushed.
pub fn remote_for(repo: &str) -> Option<String> {
    let base = std::env::var("ARUGULA_GITHUB_GIT")
        .ok()
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| "https://github.com".into());
    let mut parts = repo.split('/');
    let (Some(owner), Some(name), None) = (parts.next(), parts.next(), parts.next()) else { return None };
    let plain = |s: &str| {
        !s.is_empty() && !s.starts_with('.') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    (plain(owner) && plain(name)).then(|| format!("{}/{owner}/{name}.git", base.trim_end_matches('/')))
}

/// The daemon's own git: no system or global config, no prompts, no
/// hooks, in `dir`.
fn git(dir: &Path) -> tokio::process::Command {
    let mut c = tokio::process::Command::new("git");
    c.env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()))
        .env("HOME", "/nonexistent")
        .env("LANG", "C")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .arg("-C")
        .arg(dir)
        .args(["-c", "core.hooksPath=/dev/null"])
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    crate::agent::hosted::unprotect_oom(&mut c);
    c
}

async fn run(mut c: tokio::process::Command, what: &str) -> Result<String, String> {
    use tokio::io::AsyncReadExt as _;
    // In a group of its own: git hands a push to helpers of its own, and
    // stopping one stops them all.
    #[cfg(unix)]
    c.process_group(0);
    let mut child = c
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("can't run git to {what}: {e}"))?;
    let (mut out, mut err) = (child.stdout.take(), child.stderr.take());
    // After `child`, so it's dropped first: the group is signalled before the
    // child's own drop gives up its claim on the leader.
    let mut group = KillGroup(child.id());
    let reaped = async {
        let status = child.wait().await;
        // Nothing yields between the reaping and this, and this future is
        // what could be dropped: while the guard is armed, the leader hasn't
        // been reaped, so its id can't have gone to anyone else.
        group.0 = None;
        status
    };
    // Each drained as it fills: git blocks on a full pipe.
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let read_out = async {
        if let Some(o) = out.as_mut() {
            let _ = o.read_to_end(&mut stdout).await;
        }
    };
    let read_err = async {
        if let Some(e) = err.as_mut() {
            let _ = e.read_to_end(&mut stderr).await;
        }
    };
    let (status, (), ()) = tokio::join!(reaped, read_out, read_err);
    let status = status.map_err(|e| format!("can't run git to {what}: {e}"))?;
    if status.success() {
        Ok(String::from_utf8_lossy(&stdout).into_owned())
    } else {
        let said = String::from_utf8_lossy(&stderr);
        Err(format!("git couldn't {what}: {}", said.trim().chars().take(400).collect::<String>()))
    }
}

/// Kills a git and what it started, when what's waiting on it is dropped: a
/// session that ended while it pushes ([`push_turn`]). It holds the group's id
/// only while the leader is unreaped ([`run`]): after that the id could be
/// anyone's, and helpers still running get no signal.
struct KillGroup(Option<u32>);

impl Drop for KillGroup {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pid) = self.0.and_then(|p| i32::try_from(p).ok()) {
            let _ = nix::sys::signal::killpg(nix::unistd::Pid::from_raw(pid), nix::sys::signal::Signal::SIGKILL);
        }
    }
}

/// The commits a shallow checkout's `shallow` file names, one per line:
/// object ids, and nothing else.
pub fn shallow_of(file: &str) -> Vec<String> {
    file.lines()
        .map(str::trim)
        .filter(|l| matches!(l.len(), 40 | 64) && l.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_owned)
        .collect()
}

/// From the bundle at `bundle`, into the daemon's own bare repo `mirror`,
/// then to `remote`: session `session`'s `branch`, if it's `own` and the
/// bundle names it alone. `shallow`: the checkout's shallow commits, when
/// it's a shallow clone (module docs). The pushed commit.
#[allow(clippy::too_many_arguments)]
pub async fn push_bundle(
    mirror: &Path,
    bundle: &Path,
    session: &str,
    own: &str,
    branch: &str,
    remote: &str,
    token: Option<&str>,
    shallow: &[String],
) -> Result<String, String> {
    if !may_push(session, own, branch) {
        return Err(format!(
            "a session pushes its own branch and nothing else, not {}",
            super::super::printable(branch)
        ));
    }
    if !mirror.join("HEAD").exists() {
        std::fs::create_dir_all(mirror).map_err(|e| format!("{}: {e}", mirror.display()))?;
        run(
            {
                let mut c = git(mirror);
                c.args(["init", "-q", "--bare"]);
                c
            },
            "make the push's repo",
        )
        .await?;
    }
    if !shallow.is_empty() {
        // Each turn's, kept: what an earlier turn's bundle brought still
        // stops there.
        let file = mirror.join("shallow");
        let mut all = shallow_of(&std::fs::read_to_string(&file).unwrap_or_default());
        for c in shallow {
            if !all.contains(c) {
                all.push(c.clone());
            }
        }
        std::fs::write(&file, all.join("\n") + "\n").map_err(|e| format!("{}: {e}", file.display()))?;
    }
    let mut c = git(mirror);
    c.args(["bundle", "list-heads"]).arg(bundle);
    let heads = run(c, "read the session's bundle").await?;
    let Some(sha) = only_head(&heads, branch) else {
        return Err(format!(
            "the session's bundle names more than its branch: {}",
            super::super::printable(heads.trim())
        ));
    };
    let spec = format!("refs/heads/{branch}");
    let mut c = git(mirror);
    c.args(["fetch", "-q", "--no-tags", "--no-write-fetch-head"]).arg(bundle).arg(format!("+{spec}:{spec}"));
    run(c, "take the session's commits").await?;
    let mut c = git(mirror);
    c.args(["-c", "credential.helper=", "-c", &format!("credential.helper={HELPER}")])
        .args(["-c", "credential.useHttpPath=false", "-c", "push.followTags=false"])
        .args(["push", "--porcelain", "--no-follow-tags", "--no-verify", remote])
        .arg(format!("{spec}:{spec}"));
    if let Some(t) = token {
        c.env("ARUGULA_PUSH_TOKEN", t);
    }
    match run(c, &format!("push {branch}")).await {
        Ok(_) => Ok(sha),
        Err(e) if e.contains(GITHUB_CI_REFUSAL) => Err(CI_BEHIND.into()),
        Err(e) => Err(e),
    }
}

/// Bytes the session user's `argv` printed.
async fn as_user_bytes(u: &AsUser, argv: &[&str]) -> Result<Vec<u8>, String> {
    let argv: Vec<String> = argv.iter().map(|s| (*s).to_owned()).collect();
    let out = u
        .command(&[], &argv)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| format!("can't run {} as {}: {e}", argv[0], u.user))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().chars().take(400).collect())
    }
}

/// Revoke the push's token, the token as its own bearer: best effort (it
/// lasts an hour at most).
async fn revoke(url: &str, token: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://127.0.0.1:")) {
        return;
    }
    let Ok(http) = crate::roots::http().timeout(Duration::from_secs(20)).build() else { return };
    let r = http
        .delete(url)
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", "arugulad")
        .send()
        .await;
    if !r.is_ok_and(|r| r.status().is_success() || r.status() == reqwest::StatusCode::UNAUTHORIZED) {
        warn!("hosted: a session's push token wasn't revoked; it expires within the hour");
    }
}

/// The ledger's place for session `l`'s push: its bundle and the daemon's
/// own repo.
fn place(dir: &Path, l: &AgentSessionLedger) -> PathBuf {
    dir.join(super::super::DIR).join(super::DIR).join(format!("{}.push", l.session))
}

/// What a push of session `l` left, gone once the session ends: the
/// daemon's own repo and bundle, and a bundle a cut-off push left in its
/// user's home.
pub async fn clean(dir: &Path, l: &AgentSessionLedger) {
    let _ = std::fs::remove_dir_all(place(dir, l));
    let bundle = Path::new(&l.user.home).join(format!(".arugula-push-{}.bundle", l.session)).display().to_string();
    let _ = super::as_user(&l.user, &["rm", "-f", "--", &bundle]).await;
}

/// Once a push of session `l` is back: an `end` that came while it ran
/// cleaned the session's slot then, and the push may have made its place
/// again since (its bundle, the daemon's repo). So an ended session's is
/// cleaned again here. Whether it had ended.
pub async fn clean_if_ended(dir: &Path, l: &AgentSessionLedger) -> bool {
    let ended = super::read(dir, &l.session).ok().flatten().is_none_or(|now| now.ended.is_some());
    if ended {
        clean(dir, l).await;
    }
    ended
}

/// What [`push_turn`] left on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pushed {
    /// This turn moved the branch to the commit.
    Now(String),
    /// The branch was at the commit already (`l.pushed_head`): no push.
    Already(String),
    /// Nothing to push: no repo, or no commits of its own.
    Nothing,
}

/// Push session `l`'s branch at the end of a turn (module docs): the commit
/// that's on GitHub now, as the checkout has it, and whether this turn
/// pushed it, or why it didn't push.
pub async fn push_turn(app: &App, l: &AgentSessionLedger) -> Result<Pushed, String> {
    let Some(repo) = l.repo.as_deref() else { return Ok(Pushed::Nothing) };
    let remote =
        remote_for(repo).ok_or_else(|| format!("{} isn't a GitHub repo's name", super::super::printable(repo)))?;
    let own = format!("refs/heads/{}", l.branch);
    let head = super::as_user(&l.user, &["git", "-C", &l.checkout, "rev-parse", "--verify", "-q", &own])
        .await
        .map(|h| h.trim().to_owned())
        .map_err(|e| format!("its branch: {e}"))?;
    if l.pushed_head.as_deref() == Some(head.as_str()) {
        return Ok(Pushed::Already(head));
    }
    // Only its own commits: none past the repo's own branch, nothing to
    // push.
    let ahead = super::as_user(
        &l.user,
        &["git", "-C", &l.checkout, "rev-list", "--count", &format!("refs/remotes/origin/HEAD..{own}")],
    )
    .await
    .map(|n| n.trim() != "0")
    .unwrap_or(true);
    if !ahead {
        return Ok(Pushed::Nothing);
    }
    // Its own commits since it left the repo's branch, against the files
    // its token can't write: refused here, plainly, before a token's asked
    // for. (The agent's checkout could hide them; GitHub refuses the push
    // all the same, and that's said plainly too.)
    let ci = super::as_user(
        &l.user,
        &[
            "git",
            "-C",
            &l.checkout,
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--name-only",
            &format!("refs/remotes/origin/HEAD...{own}"),
            "--",
            WORKFLOWS,
        ],
    )
    .await
    .unwrap_or_default();
    if let Some(why) = changes_ci(&ci) {
        return Err(why);
    }
    let dir = app.control.state_dir().to_owned();
    let place = place(&dir, l);
    crate::store::private_dir(&place).map_err(|e| format!("{}: {e}", place.display()))?;
    let bundle = Path::new(&l.user.home).join(format!(".arugula-push-{}.bundle", l.session)).display().to_string();
    let made = super::as_user(&l.user, &["git", "-C", &l.checkout, "bundle", "create", "-q", &bundle, &own]).await;
    let bytes = match made {
        Ok(_) => as_user_bytes(&l.user, &["cat", "--", &bundle]).await,
        Err(e) => Err(e),
    };
    let _ = super::as_user(&l.user, &["rm", "-f", "--", &bundle]).await;
    let bytes = bytes.map_err(|e| format!("its bundle: {e}"))?;
    if bytes.len() > BUNDLE_MAX {
        return Err("its bundle is over 512 MiB".into());
    }
    let mine = place.join("in.bundle");
    std::fs::write(&mine, &bytes).map_err(|e| format!("{}: {e}", mine.display()))?;
    // The token, for this push alone.
    let ask = PushAsk { session: l.session.clone(), branch: l.branch.clone(), clone: false };
    let given: PushGiven =
        app.control.post_signed(WORK_SESSION_PUSH, &ask).await.map_err(|e| format!("asking control to push: {e:#}"))?;
    let (token, revoke_at) = match given {
        PushGiven::Given { token, revoke, .. } => (token, revoke),
        PushGiven::Refused { why } => {
            let _ = std::fs::remove_file(&mine);
            return Err(format!("control won't let it push: {why}"));
        }
    };
    let mirror = place.join("repo.git");
    let shallow = match as_user_bytes(&l.user, &["git", "-C", &l.checkout, "rev-parse", "--git-path", "shallow"]).await
    {
        Ok(at) => {
            let at = String::from_utf8_lossy(&at).trim().to_owned();
            let at = Path::new(&l.checkout).join(at).display().to_string();
            let file = as_user_bytes(&l.user, &["cat", "--", &at]).await.unwrap_or_default();
            shallow_of(&String::from_utf8_lossy(&file))
        }
        Err(_) => vec![],
    };
    // The session ending stops the push: a revoke saying `running stop`, or
    // a person's Stop. One that ends with its turn (`running finish`) ends
    // after this.
    let ended = async {
        loop {
            tokio::time::sleep(ENDED_EVERY).await;
            let now = super::read(app.control.state_dir(), &l.session).ok().flatten();
            if now.is_none_or(|now| now.ended.is_some()) {
                return;
            }
        }
    };
    let pushing = tokio::time::timeout(
        PUSH_MAX,
        push_bundle(&mirror, &mine, &l.session, &l.branch, &l.branch, &remote, Some(&token), &shallow),
    );
    let pushed = tokio::select! {
        r = pushing => r.unwrap_or_else(|_| Err("the push took too long".into())),
        () = ended => Err("the session ended: its push was stopped".into()),
    };
    revoke(&revoke_at, &token).await;
    forget(token);
    let _ = std::fs::remove_file(&mine);
    match &pushed {
        Ok(sha) => info!(session = l.session, branch = l.branch, head = sha, "hosted: pushed a session's branch"),
        Err(e) => warn!(session = l.session, branch = l.branch, error = e, "hosted: a session's push failed"),
    }
    let sha = pushed?;
    if sha != head {
        return Err(format!("it pushed {sha}, not {head}: the branch moved under it"));
    }
    Ok(Pushed::Now(head))
}

/// A token's bytes, zeroed once it's done with.
fn forget(token: String) {
    let mut t = token.into_bytes();
    t.iter_mut().for_each(|b| *b = 0);
    std::hint::black_box(&t);
}

/// Clone session `l`'s repo into `stage`, shallow, from GitHub (module
/// docs): for a repo linked to its project that no box's setup cloned. Its
/// origin is the repo on GitHub, with no credentials in it.
pub async fn clone_linked(app: &App, l: &AgentSessionLedger, stage: &Path) -> Result<(), String> {
    let repo = l.repo.as_deref().ok_or("the session has no repo")?;
    let remote =
        remote_for(repo).ok_or_else(|| format!("{} isn't a GitHub repo's name", super::super::printable(repo)))?;
    let ask = PushAsk { session: l.session.clone(), branch: l.branch.clone(), clone: true };
    let given: PushGiven = app
        .control
        .post_signed(WORK_SESSION_PUSH, &ask)
        .await
        .map_err(|e| format!("asking control to clone: {e:#}"))?;
    let (token, revoke_at) = match given {
        PushGiven::Given { token, revoke, .. } => (token, revoke),
        PushGiven::Refused { why } => return Err(format!("control won't let it clone: {why}")),
    };
    let cloned = clone_shallow(stage, &remote, Some(&token)).await;
    revoke(&revoke_at, &token).await;
    forget(token);
    match &cloned {
        Ok(()) => info!(session = l.session, repo, "hosted: cloned a linked repo no box has for a session"),
        Err(e) => warn!(session = l.session, repo, error = e, "hosted: cloning a session's linked repo failed"),
    }
    cloned
}

/// `remote`'s default branch, one commit deep, into `stage`, by the
/// daemon's own git, `token` reaching it as a push's does.
pub async fn clone_shallow(stage: &Path, remote: &str, token: Option<&str>) -> Result<(), String> {
    let parent = stage.parent().ok_or("the clone has nowhere to go")?;
    std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let mut c = git(parent);
    c.args(["-c", "credential.helper=", "-c", &format!("credential.helper={HELPER}")])
        .args(["-c", "credential.useHttpPath=false"])
        .args(["clone", "-q", "--depth", "1", "--no-tags", "--single-branch", "--", remote])
        .arg(stage);
    if let Some(t) = token {
        c.env("ARUGULA_PUSH_TOKEN", t);
    }
    run(c, "clone it").await.map(|_| ())
}

// Process groups, `sh` and `ps`: Unix only, as the group's kill is.
#[cfg(all(test, unix))]
mod tests {
    use std::time::Duration;

    use super::run;

    fn command(script: &str) -> tokio::process::Command {
        let mut c = tokio::process::Command::new("sh");
        c.args(["-c", script]).kill_on_drop(true);
        c
    }

    fn alive(pid: &str) -> bool {
        let out = std::process::Command::new("ps").args(["-o", "stat=", "-p", pid]).output().unwrap();
        let stat = String::from_utf8_lossy(&out.stdout);
        !stat.trim().is_empty() && !stat.trim().starts_with('Z')
    }

    /// `script` runs until it has written its helper's pid to `file`, and for
    /// `then` after, and is stopped (dropped): the pid.
    async fn stopped_after(script: &str, file: &std::path::Path, then: Duration) -> String {
        let written = async {
            loop {
                if let Ok(p) = std::fs::read_to_string(file)
                    && p.ends_with('\n')
                {
                    tokio::time::sleep(then).await;
                    return p.trim().to_owned();
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::select! {
            r = run(command(script), "run") => panic!("it runs until it's stopped: {r:?}"),
            pid = written => pid,
        }
    }

    /// Stopped while its leader runs, the group goes, helper and all. Once the
    /// leader has been reaped its id may be someone else's, so nothing is
    /// signalled, though a helper holding its pipe keeps the wait going.
    #[tokio::test]
    async fn a_group_is_signalled_only_while_its_leader_is_unreaped() {
        let dir = std::env::temp_dir().join(format!("arugula-kill-group-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let helper = dir.join("running.pid");
        let script = format!("sleep 60 & echo $! > {}; wait", helper.display());
        let pid = stopped_after(&script, &helper, Duration::ZERO).await;
        for _ in 0..500 {
            if !alive(&pid) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(!alive(&pid), "the helper goes with its leader");

        // Long enough for its leader, which exits at once, to be reaped.
        let helper = dir.join("reaped.pid");
        let script = format!("sleep 60 & echo $! > {}; exit 0", helper.display());
        let pid = stopped_after(&script, &helper, Duration::from_secs(2)).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(alive(&pid), "its leader was reaped: nothing was signalled");
        let _ = std::process::Command::new("kill").args(["-KILL", &pid]).status();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
