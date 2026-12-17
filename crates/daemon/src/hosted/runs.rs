//! Runs under the project's standing grant (M211, "One standing grant per
//! project starts runs", aru-099): what a hosted machine checks before the
//! platform's start goes ahead, with every owner's device asleep.
//!
//! The platform sends the grant with each start (`runs.start`). The machine
//! checks it with what it pinned at enrollment and each refresh, not the
//! platform's word ([`check`]): an owner of its project signed it, for its
//! own project and the delegation it was enrolled under, that delegation
//! isn't revoked, it covers what's asked, it hasn't expired, and no owner
//! revoked it. A v2 grant (DK6, aru-126) is an owner's passkey assertion
//! over its bytes, checked against that owner's passkey log as the machine
//! pinned it from control (the platform's copy, carried with the start,
//! only takes keys away). A v1, from before, an owner's browser's device
//! signature, no longer counts: since device keys went (Arugula #2308) the
//! machine holds no device's certificate to check one by.
//!
//! Revokes are S37's: an owner's passkey's since DK6 (a device's before,
//! which no longer counts, as a v1 grant doesn't), relayed by the platform
//! (`runs.revoke`, and with every start).
//! Each takes back every grant of the project under its delegation made by
//! its time, v1 or v2. The machine checks a revoke's signature once, when
//! it first hears it, and **keeps** the newest
//! (`<state>/run-grant-revokes.json`): after that it counts without being
//! checked again, so the platform can't bring a grant back by leaving the
//! revoke out, or by dropping its signer's certificate or passkey from what
//! it sends. A machine that never heard a revoke honours the grant until it
//! expires.
//!
//! **Newest seen** (`<state>/run-grant-newest.json`). A grant that took
//! another's place doesn't undo the old one's signature, so the machine
//! keeps which is the newest it has seen check out, and refuses any older
//! ([`SUPERSEDED`]). The order is the `made` a grant signs, then its id. An
//! owner's clock can be off, so the platform is what makes that order the
//! order they were given: it takes a grant only if its `made` is past every
//! grant the project has had, and the page signs one past the last. A machine
//! that's only ever seen the old one can't know: it goes by it until it's
//! told otherwise, or the grant expires.
//!
//! The kept file fails closed: once a revoke was kept (a marker beside it
//! says so), a missing or unreadable file refuses every start. It's in
//! arugulad's state directory, which runs must never be able to write
//! (M212: run as another user, or outside it).
//!
//! The grant gates what the platform starts, and every turn of a thread's
//! agent session, whoever or whatever asks for it. People's other use of the
//! machine (its owners and editors, M180) doesn't go through it.
//!
//! A start that names a run (M212) has the machine pull its work at once
//! (`crate::work`); the run is checked again here ([`allows`]) before it
//! starts. A revoke that says `running stop` stops the runs going under
//! the grants it covers (`crate::work::stop_revoked`). A thread's agent
//! session is checked the same way for `runs.instruct`, before it's taken
//! and before each turn, and any revoke ends it ([`revoke_over`]).

use std::{path::Path, sync::Mutex};

use anyhow::Context as _;
use arugula_control_wire::{
    forge::OpAnswer,
    runs::{RunRevoke, RunStart},
};
use arugula_e2e::{
    hosted::{Owner, Owners},
    now_ms,
    passkey::{Log, Origins},
    project_grant::{self, GrantRefusal, GrantRevoke, ProjectGrant, Revokes, Running, Signers},
    team::AccountCerts,
};
use tracing::{info, warn};

use crate::control::Saved;

/// The revokes this machine checked and kept, in its state directory.
const FILE: &str = "run-grant-revokes.json";
/// Written before [`FILE`] first is: a revoke was kept, so [`FILE`] must be
/// there.
const MARKER: &str = "run-grant-revokes.kept";

/// The newest grant this machine has seen check out.
const NEWEST: &str = "run-grant-newest.json";

/// One writer at a time for [`FILE`] and [`NEWEST`].
static KEPT: Mutex<()> = Mutex::new(());

/// Why a start was refused: a code the platform shows, and what it means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refused {
    pub code: &'static str,
    pub says: &'static str,
}

impl From<GrantRefusal> for Refused {
    fn from(r: GrantRefusal) -> Self {
        Refused { code: r.code(), says: r.says() }
    }
}

const NOT_HOSTED: Refused = Refused { code: "not_hosted", says: "this machine isn't a hosted machine" };
const WRONG_WORKSPACE: Refused =
    Refused { code: "wrong_workspace", says: "this hosted machine is another workspace's" };
/// A session's work listed no grant.
pub const NO_GRANT: Refused = Refused {
    code: "no_grant",
    says: "this project has no standing grant for agent sessions: an owner of the project allows them with a passkey",
};
/// What's refused for what this machine pinned of who may sign, which a
/// refresh brings up to date.
pub const PIN_CAN_CHANGE: &[&str] = &[
    GrantRefusal::Unsigned.code(),
    GrantRefusal::NotAnOwner.code(),
    GrantRefusal::PasskeyLog.code(),
    GrantRefusal::Passkey.code(),
];
/// A newer grant took this one's place, as this machine has seen.
pub const SUPERSEDED: Refused = Refused {
    code: "grant_superseded",
    says: "a newer standing grant of this project has taken this one's place: this machine has seen it",
};
const UNREADABLE: Refused = Refused {
    code: "revokes_unreadable",
    says: "this hosted machine can't read the revokes it kept, so it starts nothing: rebuild the workspace",
};

/// No device's certificates (Arugula #2308): what a project's owners are
/// checked by now is their passkeys alone.
static NO_CERTS: std::sync::LazyLock<AccountCerts> = std::sync::LazyLock::new(AccountCerts::new);

/// Who may sign for the machine's project, from what it pinned: the
/// team's roster control sent, or the project's account. With no device's
/// certificate, so only an owner's passkey signs (DK6).
pub fn owners(saved: &Saved) -> Option<Owners<'_>> {
    let pin = saved.hosted()?;
    match pin.delegation.owner()? {
        Owner::Team(_) => {
            let team = pin.team.as_ref()?;
            Some(Owners::Team { roster: team.roster.as_ref()?, certs: &NO_CERTS })
        }
        Owner::Account(_) => Some(Owners::Account { trust: saved.trust()?, certs: &[], revocations: &[] }),
    }
}

/// No passkey logs pinned.
static NO_LOGS: std::collections::BTreeMap<String, Log> = std::collections::BTreeMap::new();
/// No origins pinned: no passkey counts.
static NO_ORIGINS: Origins = Origins::new();

/// Who may sign for the machine's project and what it checks them by
/// (DK6): `owners`, with the passkey logs and origins it pinned from
/// control (as a deploy's box does, DK4: each log only ever extended, the
/// origins only shrunk; none pinned, no passkey counts).
pub fn signers<'a>(saved: &'a Saved, owners: &'a Owners<'a>) -> Signers<'a> {
    let pin = saved.hosted();
    Signers {
        pinned: arugula_e2e::deploy::Pinned {
            owners,
            passkey_logs: pin.map_or(&NO_LOGS, |p| &p.passkey_logs),
            origins: pin.and_then(|p| p.passkey_origins.as_ref()).unwrap_or(&NO_ORIGINS),
        },
    }
}

/// Whether the platform may do `s.cap` on this machine under `s.grant` at
/// `now`, with the revokes it sent (checked now) and the ones `kept` here
/// (checked when they were kept).
pub fn check(saved: &Saved, s: &RunStart, kept: &[GrantRevoke], now: u64) -> Result<(), Refused> {
    let Some(pin) = saved.hosted() else { return Err(NOT_HOSTED) };
    if s.workspace != pin.cert.workspace {
        return Err(WRONG_WORKSPACE);
    }
    if s.project != pin.cert.project {
        return Err(GrantRefusal::WrongProject.into());
    }
    let owners = owners(saved).ok_or(GrantRefusal::Unsigned)?;
    let revokes = Revokes { closed: &pin.closed, sent: &s.revokes, kept };
    let signers = signers(saved, &owners);
    project_grant::check(&s.grant, &pin.delegation, revokes, &signers, s.passkey_log.as_ref(), &s.cap, now)?;
    Ok(())
}

/// The revokes kept here. Fails closed: a file that isn't there though a
/// revoke was kept (the marker), or that doesn't read, is an error, never
/// "none".
fn read_kept(dir: &Path) -> anyhow::Result<Vec<GrantRevoke>> {
    match std::fs::read(dir.join(FILE)) {
        Ok(b) => serde_json::from_slice(&b).context("the kept revokes don't read"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !dir.join(MARKER).exists() => Ok(vec![]),
        Err(e) => Err(anyhow::Error::new(e).context("the kept revokes are missing")),
    }
}

/// A grant's place in the order (module docs).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
struct Newest {
    made: u64,
    id: String,
}

impl Newest {
    fn of(g: &ProjectGrant) -> Self {
        Newest { made: g.made, id: g.id.clone() }
    }
}

/// The newest grant seen here. As [`read_kept`], one that doesn't read is an
/// error, never "none".
fn read_newest(dir: &Path) -> anyhow::Result<Option<Newest>> {
    match std::fs::read(dir.join(NEWEST)) {
        Ok(b) => Ok(Some(serde_json::from_slice(&b).context("the newest grant seen doesn't read")?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(anyhow::Error::new(e).context("the newest grant seen can't be read")),
    }
}

/// `g`, which checked out, against the newest seen here: refused if it's
/// older, else it's the newest now.
fn fresh(dir: &Path, g: &ProjectGrant) -> Result<(), Refused> {
    let _held = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let newest = read_newest(dir).map_err(|e| {
        warn!(error = %format!("{e:#}"), "hosted: refusing starts: the newest grant seen can't be read");
        UNREADABLE
    })?;
    let this = Newest::of(g);
    if newest.as_ref().is_some_and(|n| *n > this) {
        return Err(SUPERSEDED);
    }
    if newest.as_ref() != Some(&this) {
        let wrote = serde_json::to_vec(&this)
            .map_err(anyhow::Error::new)
            .and_then(|b| crate::store::write_atomic(&dir.join(NEWEST), &b).map_err(anyhow::Error::new));
        if let Err(e) = wrote {
            warn!(error = %format!("{e:#}"), "hosted: can't keep the newest grant seen");
        }
    }
    Ok(())
}

/// Have seen `g`, the project's grant as the platform lists it, whatever it
/// gives: a narrower one takes an older one's place too. Nothing if it
/// doesn't check out.
pub fn notice(app: &crate::server::App, project: &str, workspace: &str, g: &ProjectGrant, carried: Option<&Log>) {
    let dir = app.control.state_dir();
    if read_newest(dir).ok().flatten().is_some_and(|n| n >= Newest::of(g)) {
        return;
    }
    let Some(cap) = g.caps.first().cloned() else { return };
    let start = RunStart {
        project: project.to_owned(),
        workspace: workspace.to_owned(),
        run: None,
        cap,
        grant: g.clone(),
        revokes: vec![],
        passkey_log: carried.cloned(),
    };
    let _ = allows(app, &start);
}

/// Keep the revokes among `revokes` that are about this machine (its
/// project and delegation) and that one of its project's owners signed,
/// checked at `now`: the newest one, as it covers what any older one did.
/// Whether it kept one.
fn keep(dir: &Path, saved: &Saved, revokes: &[GrantRevoke], now: u64) -> anyhow::Result<bool> {
    let (Some(pin), Some(owners)) = (saved.hosted(), owners(saved)) else { return Ok(false) };
    let delegation = pin.delegation.id();
    let signers = signers(saved, &owners);
    let Some(newest) = revokes
        .iter()
        .filter(|r| {
            r.project == pin.cert.project
                && r.delegation == delegation
                && r.signed_for(&pin.delegation.owner, &signers, now)
        })
        .max_by_key(|r| r.at)
    else {
        return Ok(false);
    };
    let _held = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let mut kept = read_kept(dir)?;
    if kept.iter().any(|k| k.project == newest.project && k.delegation == newest.delegation && k.at >= newest.at) {
        return Ok(false);
    }
    kept.retain(|k| !(k.project == newest.project && k.delegation == newest.delegation));
    kept.push(newest.clone());
    crate::store::write_atomic(&dir.join(MARKER), b"")?;
    crate::store::write_atomic(&dir.join(FILE), &serde_json::to_vec_pretty(&kept)?)?;
    Ok(true)
}

fn saved(app: &crate::server::App) -> Option<Saved> {
    app.control.enrolled().map(|e| e.saved.clone())
}

/// Whether the platform may do `s.cap` here under `s.grant` now: the
/// revokes it carries kept first, then [`check`]ed with every revoke kept
/// here. What a start asks, and what a run checks before it starts (M212).
pub fn allows(app: &crate::server::App, s: &RunStart) -> Result<(), Refused> {
    let Some(saved) = saved(app) else { return Err(NOT_HOSTED) };
    let dir = app.control.state_dir();
    let now = now_ms();
    if let Err(e) = keep(dir, &saved, &s.revokes, now) {
        warn!(error = %format!("{e:#}"), "hosted: can't keep a standing grant's revoke");
    }
    let kept = match read_kept(dir) {
        Ok(k) => k,
        Err(e) => {
            warn!(error = %format!("{e:#}"), "hosted: refusing starts: the kept revokes can't be read");
            return Err(UNREADABLE);
        }
    };
    check(&saved, s, &kept, now)?;
    fresh(dir, &s.grant)
}

/// Keep what's about this machine among `revokes` (they come with each
/// pull, M212), checked as a relayed revoke is.
pub fn keep_revokes(app: &crate::server::App, revokes: &[GrantRevoke]) {
    let Some(saved) = saved(app) else { return };
    if let Err(e) = keep(app.control.state_dir(), &saved, revokes, now_ms()) {
        warn!(error = %format!("{e:#}"), "hosted: can't keep a standing grant's revoke");
    }
}

/// Whether the runs going under `g` stop (M212): a revoke kept here covers
/// it and says `running stop`; or the kept revokes can't be read, which
/// fails closed.
pub fn stops(app: &crate::server::App, g: &ProjectGrant) -> bool {
    match read_kept(app.control.state_dir()) {
        Ok(kept) => kept.iter().any(|r| r.running == Running::Stop && r.covers(g)),
        Err(_) => true,
    }
}

/// The kept revoke's word on a session here, under `grant` (the last one
/// that checked out for it), taken at `taken_at`: `None` when none takes it
/// back, else whether a turn under way finishes first. A session from
/// before sessions held a grant has none to compare, so a revoke made since
/// it was taken covers it. Revokes that can't be read fail closed.
pub fn revoke_over(app: &crate::server::App, grant: Option<&ProjectGrant>, taken_at: u64) -> Option<Running> {
    match read_kept(app.control.state_dir()) {
        Ok(kept) => over(&kept, grant, taken_at),
        Err(_) => Some(Running::Stop),
    }
}

/// [`revoke_over`], of the revokes `kept`.
fn over(kept: &[GrantRevoke], grant: Option<&ProjectGrant>, taken_at: u64) -> Option<Running> {
    let covering = |r: &&GrantRevoke| grant.map_or(r.at >= taken_at, |g| r.covers(g));
    let mut covers = kept.iter().filter(covering).peekable();
    covers.peek()?;
    Some(if covers.any(|r| r.running == Running::Stop) { Running::Stop } else { Running::Finish })
}

/// `runs.start`: check the grant, and answer. A start that names a run
/// (M212) has the machine ask for its work now: the run itself comes that
/// way, and is checked again before it starts.
pub fn start(app: &crate::server::App, s: &RunStart) -> OpAnswer {
    match allows(app, s) {
        Ok(()) => {
            info!(
                grant = s.grant.id,
                cap = s.cap,
                run = s.run.as_deref().unwrap_or("-"),
                "hosted: a start under the project's standing grant checks out"
            );
            if s.run.is_some() {
                crate::work::nudge();
            }
            OpAnswer::Done { url: None, routed: None }
        }
        Err(r) => {
            info!(grant = s.grant.id, code = r.code, "hosted: refused a start under the project's standing grant");
            refused(r)
        }
    }
}

/// `runs.revoke`: keep it, if it's about this machine and an owner of its
/// project signed it.
pub fn revoke(app: &crate::server::App, r: &RunRevoke) -> OpAnswer {
    let Some(saved) = saved(app) else { return refused(NOT_HOSTED) };
    let stop = r.revoke.running == Running::Stop;
    let now = now_ms();
    match keep(app.control.state_dir(), &saved, std::slice::from_ref(&r.revoke), now) {
        Ok(true) => {
            info!(
                delegation = r.revoke.delegation,
                at = r.revoke.at,
                stop,
                "hosted: the project's standing grants were revoked"
            );
            // What it stops goes now: nothing here waits on control. A
            // session it ends with its turn is ended then, by what follows it.
            crate::work::stop_revoked(app);
            crate::work::nudge();
            OpAnswer::Done { url: None, routed: None }
        }
        // Not this machine's, not an owner's, or an older one than it has.
        Ok(false) => {
            let signed = saved
                .hosted()
                .zip(owners(&saved))
                .is_some_and(|(p, o)| r.revoke.signed_for(&p.delegation.owner, &signers(&saved, &o), now));
            if signed { OpAnswer::Done { url: None, routed: None } } else { refused(GrantRefusal::Unsigned.into()) }
        }
        Err(e) => OpAnswer::Failed { error: format!("{e:#}") },
    }
}

fn refused(r: Refused) -> OpAnswer {
    OpAnswer::Cant { why: format!("{}: {}", r.code, r.says) }
}

#[cfg(test)]
pub(crate) mod tests {
    use arugula_control_wire::hosted;
    use arugula_e2e::{
        DeviceKeys, Trust,
        hosted::{Delegation, HostedCert, HostedKey},
        passkey::{Assertion, Change, Draft, EDDSA, Event, NO_AAGUID, origins_of_sites},
        project_grant::ProjectGrant,
    };
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};
    use sha2::{Digest as _, Sha256};

    use super::*;

    /// Control's hosted key in [`machine`].
    pub(crate) const MACHINE_KEY: [u8; 32] = [7; 32];

    /// One of `acct1`'s passkeys at `c.test` (an Ed25519 key, as a device's
    /// is), by its credential id.
    pub(crate) struct Passkey {
        id: &'static str,
        keys: DeviceKeys,
    }

    impl Passkey {
        fn new(id: &'static str) -> Self {
            Self { id, keys: DeviceKeys::generate() }
        }

        /// Its assertion over `challenge`, from `https://c.test`.
        fn sign(&self, challenge: &str) -> Assertion {
            let cd = serde_json::json!({ "type": "webauthn.get", "challenge": challenge, "origin": "https://c.test" })
                .to_string();
            let mut data = Sha256::digest(b"c.test").to_vec();
            data.extend_from_slice(&[0x05, 0, 0, 0, 0]);
            let mut msg = data.clone();
            msg.extend_from_slice(&Sha256::digest(cd.as_bytes()));
            Assertion {
                id: self.id.into(),
                client_data_json: B64.encode(cd.as_bytes()),
                authenticator_data: B64.encode(&data),
                signature: B64.encode(self.keys.signature(&msg)),
            }
        }

        /// Its addition to `acct1`'s log, after `prev`.
        fn added(&self, at: u64, prev: Option<&Event>) -> Event {
            Draft {
                account: "acct1".into(),
                event: Change::Added,
                credential: self.id.into(),
                rp: "c.test".into(),
                alg: EDDSA,
                key: self.keys.sign_public().to_vec(),
                aaguid: NO_AAGUID.into(),
                at,
                by: "signup".into(),
            }
            .after(prev)
        }
    }

    /// A hosted machine of an account's project, enrolled under a
    /// delegation from the account's root device, with the account's
    /// passkey log pinned: its laptop's passkey and its phone's.
    pub(crate) fn machine() -> (Saved, Delegation, Passkey, Passkey) {
        let root = DeviceKeys::generate();
        let (laptop, phone) = (Passkey::new("laptop"), Passkey::new("phone"));
        let first = laptop.added(1, None);
        let second = phone.added(2, Some(&first));
        let log = Log { account: "acct1".into(), events: vec![first, second], began: None };
        let key = HostedKey::from_seed(&MACHINE_KEY);
        let d = Delegation {
            project: "prj_1".into(),
            owner: "account:acct1".into(),
            key: key.public(),
            at: 1,
            by: root.id(),
            sig: String::new(),
        };
        let keys = DeviceKeys::generate();
        let (noise, sign) = (hex::encode(keys.noise_public), hex::encode(keys.sign_public()));
        let mut cert = HostedCert::new(&d, "hw_1", "box", &noise, &sign, 2);
        key.sign(&mut cert);
        let got = hosted::Enrollment {
            url: "http://control".into(),
            cert,
            delegation: d.clone(),
            revocations: vec![],
            closed: vec![],
            team: None,
            roster: None,
            certs: Default::default(),
            trust: Some(Trust { account: "acct1".into(), root: root.id() }),
            account_certs: vec![],
            account_revocations: vec![],
            locked: false,
            lock: None,
            legacy_app_children: None,
            passkey_logs: Some([("acct1".to_owned(), log)].into()),
            passkey_origins: Some(origins_of_sites(["https://c.test"])),
            purpose: None,
        };
        (super::super::trust::saved_from(got, &keys, None).unwrap(), d, laptop, phone)
    }

    /// A grant `by` signed (v2, DK6).
    fn grant(d: &Delegation, by: &Passkey, made: u64) -> ProjectGrant {
        let mut g = ProjectGrant::v2(d, "acct1", made, made + 1_000_000);
        g.passkey = Some(by.sign(&g.passkey_challenge()));
        g
    }

    /// A revoke of `g`'s delegation's grants `by` signed (DK6).
    fn revoke(g: &ProjectGrant, delegation: &str, running: Running, at: u64, by: &Passkey) -> GrantRevoke {
        let mut r = GrantRevoke::v3(&g.project, delegation, running, at, "acct1");
        r.passkey = Some(by.sign(&r.passkey_challenge()));
        r
    }

    fn start(g: &ProjectGrant) -> RunStart {
        RunStart {
            project: "prj_1".into(),
            workspace: "hw_1".into(),
            run: None,
            cap: "runs.start".into(),
            grant: g.clone(),
            revokes: vec![],
            passkey_log: None,
        }
    }

    #[test]
    fn a_start_checks_the_grant_against_the_enrollment() {
        let (saved, d, laptop, _) = machine();
        let g = grant(&d, &laptop, 10);
        assert_eq!(check(&saved, &start(&g), &[], 20), Ok(()));
        // Another workspace's start, another project's, a grant signed by
        // someone else, one for another delegation.
        let s = RunStart { workspace: "hw_2".into(), ..start(&g) };
        assert_eq!(check(&saved, &s, &[], 20), Err(WRONG_WORKSPACE));
        let s = RunStart { project: "prj_2".into(), ..start(&g) };
        assert_eq!(check(&saved, &s, &[], 20).unwrap_err().code, "grant_wrong_project");
        let forged = grant(&d, &Passkey::new("laptop"), 10);
        assert_eq!(check(&saved, &start(&forged), &[], 20).unwrap_err().code, "grant_passkey");
        let other = Delegation { at: 5, ..d.clone() };
        let moved = grant(&other, &laptop, 10);
        assert_eq!(check(&saved, &start(&moved), &[], 20).unwrap_err().code, "grant_wrong_delegation");
        // A machine that isn't hosted.
        let plain = Saved { kind: crate::control::MachineKind::Personal, ..saved.clone() };
        assert_eq!(check(&plain, &start(&g), &[], 20), Err(NOT_HOSTED));
    }

    /// Arugula #2308: a grant or a revoke an owner's device signed (v1, from
    /// before DK6) counts no more: the machine holds no device's
    /// certificate to check one by.
    #[test]
    fn a_devices_grant_or_revoke_counts_no_more() {
        let (saved, d, laptop, _) = machine();
        let root = DeviceKeys::generate();
        let mut v1 = ProjectGrant {
            v: project_grant::V1,
            account: String::new(),
            by: root.id(),
            ..ProjectGrant::v2(&d, "", 10, 1_000_000)
        };
        v1.sig = hex::encode(root.signature(v1.body().as_bytes()));
        assert_eq!(check(&saved, &start(&v1), &[], 20).unwrap_err().code, "grant_unsigned");
        let g = grant(&d, &laptop, 10);
        let mut by_device = GrantRevoke {
            v: project_grant::REVOKE_DEVICE,
            account: String::new(),
            by: root.id(),
            ..GrantRevoke::v3(&g.project, &g.delegation, Running::Stop, 30, "")
        };
        by_device.sig = hex::encode(root.signature(by_device.body().as_bytes()));
        let dir = super::super::scratch("run-grant-device");
        assert!(!keep(&dir, &saved, std::slice::from_ref(&by_device), 30).unwrap());
        let s = RunStart { revokes: vec![by_device], ..start(&g) };
        assert_eq!(check(&saved, &s, &[], 40), Ok(()));
    }

    /// The newest grant seen here: one older refused, by `made` then by id,
    /// whichever clock signed it; the same one, and a newer one, taken; and a
    /// file that doesn't read refuses.
    #[test]
    fn a_grant_older_than_the_newest_seen_is_refused() {
        let (_, d, laptop, _) = machine();
        let dir = super::super::scratch("run-grant-newest");
        let (old, new) = (grant(&d, &laptop, 10), grant(&d, &laptop, 20));
        assert_eq!(fresh(&dir, &old), Ok(()));
        assert_eq!(fresh(&dir, &old), Ok(()), "the same one again");
        assert_eq!(fresh(&dir, &new), Ok(()));
        assert_eq!(fresh(&dir, &old), Err(SUPERSEDED));
        assert_eq!(fresh(&dir, &new), Ok(()));
        let later = grant(&d, &laptop, 30);
        assert_eq!(fresh(&dir, &later), Ok(()));
        assert_eq!(fresh(&dir, &new), Err(SUPERSEDED));
        std::fs::write(dir.join(NEWEST), b"not json").unwrap();
        assert_eq!(fresh(&dir, &later), Err(UNREADABLE));
    }

    /// Which revoke takes a session back: one covering the grant it holds,
    /// however its clock reads; one made since it was taken, for a session
    /// from before sessions held a grant; `stop` over `finish`.
    #[test]
    fn a_session_is_taken_back_by_a_revoke_covering_its_grant() {
        let (_, d, laptop, _) = machine();
        let g = grant(&d, &laptop, 10);
        let r = |running, at| revoke(&g, &g.delegation, running, at, &laptop);
        // A grant made after the revoke is a new one.
        assert_eq!(over(&[r(Running::Stop, 9)], Some(&g), 1000), None);
        assert_eq!(over(&[r(Running::Stop, 10)], Some(&g), 1000), Some(Running::Stop));
        assert_eq!(over(&[r(Running::Finish, 30)], Some(&g), 1000), Some(Running::Finish));
        assert_eq!(over(&[], Some(&g), 1000), None);
        // No grant held: by when it was taken.
        assert_eq!(over(&[r(Running::Finish, 30)], None, 40), None);
        assert_eq!(over(&[r(Running::Finish, 40)], None, 40), Some(Running::Finish));
        let (a, b) = (r(Running::Finish, 50), r(Running::Stop, 50));
        assert_eq!(over(&[a, b], None, 40), Some(Running::Stop));
    }

    #[test]
    fn a_revoke_heard_once_is_kept() {
        let (saved, d, laptop, _) = machine();
        let dir = super::super::scratch("run-grant");
        let g = grant(&d, &laptop, 10);
        let r = revoke(&g, &g.delegation, Running::Finish, 30, &laptop);
        // A revoke nobody in the project signed isn't kept, nor one for
        // another delegation.
        let spite = revoke(&g, &g.delegation, Running::Stop, 30, &Passkey::new("laptop"));
        assert!(!keep(&dir, &saved, &[spite], 30).unwrap());
        let elsewhere = revoke(&g, "another", Running::Stop, 30, &laptop);
        assert!(!keep(&dir, &saved, &[elsewhere], 30).unwrap());
        assert!(read_kept(&dir).unwrap().is_empty());
        assert!(keep(&dir, &saved, std::slice::from_ref(&r), 30).unwrap());
        assert!(!keep(&dir, &saved, std::slice::from_ref(&r), 30).unwrap(), "once");
        // The platform leaves it out of the next start: still revoked.
        assert_eq!(check(&saved, &start(&g), &read_kept(&dir).unwrap(), 40).unwrap_err().code, "grant_revoked");
        // A grant made after it isn't.
        let g2 = grant(&d, &laptop, 50);
        assert_eq!(check(&saved, &start(&g2), &read_kept(&dir).unwrap(), 60), Ok(()));
        // A newer revoke takes its place; an older one doesn't.
        let r2 = revoke(&g, &g.delegation, Running::Finish, 55, &laptop);
        assert!(keep(&dir, &saved, &[r.clone(), r2.clone()], 30).unwrap());
        assert!(!keep(&dir, &saved, std::slice::from_ref(&r), 30).unwrap());
        assert_eq!(read_kept(&dir).unwrap(), [r2]);
        assert_eq!(check(&saved, &start(&g2), &read_kept(&dir).unwrap(), 60).unwrap_err().code, "grant_revoked");
    }

    /// Signed with the laptop's passkey, revoked with the phone's; then the
    /// phone's passkey is removed: sent again, the revoke no longer checks
    /// out, and kept, it still counts.
    #[test]
    fn a_kept_revoke_survives_its_signers_removal() {
        let (saved, d, laptop, phone) = machine();
        let dir = super::super::scratch("run-grant-refresh");
        let g = grant(&d, &laptop, 10);
        let r = revoke(&g, &g.delegation, Running::Finish, 30, &phone);
        assert!(keep(&dir, &saved, std::slice::from_ref(&r), 30).unwrap());
        let mut removed = saved.clone();
        let log = removed.hosted_mut().unwrap().passkey_logs.get_mut("acct1").unwrap();
        let e = log.events[1].removal(25, "reset").placed_after(log.events.last());
        log.events.push(e);
        let s = RunStart { revokes: vec![r.clone()], ..start(&g) };
        assert_eq!(check(&removed, &s, &[], 40), Ok(()));
        assert_eq!(check(&removed, &s, &read_kept(&dir).unwrap(), 40).unwrap_err().code, "grant_revoked");
    }

    #[test]
    fn the_kept_revokes_fail_closed() {
        let (saved, d, laptop, _) = machine();
        let dir = super::super::scratch("run-grant-closed");
        assert!(read_kept(&dir).unwrap().is_empty(), "never had one");
        let g = grant(&d, &laptop, 10);
        let r = revoke(&g, &g.delegation, Running::Finish, 30, &laptop);
        assert!(keep(&dir, &saved, &[r], 30).unwrap());
        std::fs::write(dir.join(FILE), "not json").unwrap();
        assert!(read_kept(&dir).is_err(), "corrupt");
        std::fs::remove_file(dir.join(FILE)).unwrap();
        assert!(read_kept(&dir).is_err(), "missing, though one was kept");
    }

    /// Control's word that the delegation ended stops its grants (it says
    /// so for one an owner revoked too, Arugula #2308).
    #[test]
    fn an_ended_delegation_stops_its_grants() {
        let (mut saved, d, laptop, _) = machine();
        let g = grant(&d, &laptop, 10);
        assert_eq!(check(&saved, &start(&g), &[], 40), Ok(()));
        saved.hosted_mut().unwrap().closed.push(HostedKey::from_seed(&MACHINE_KEY).close(&d, 30));
        assert_eq!(check(&saved, &start(&g), &[], 40).unwrap_err().code, "delegation_revoked");
    }

    /// DK6: a v2 grant counts by the passkey log the machine pinned from
    /// control (none pinned: refused), and a passkey revoke heard once is
    /// kept: it holds after its passkey is removed.
    #[test]
    fn a_passkey_grant_and_its_revoke() {
        let (mut saved, d, laptop, phone) = machine();
        let g = grant(&d, &laptop, 10);
        // Signed with the other passkey, which stays.
        let by_phone = grant(&d, &phone, 10);
        let pinned = saved.hosted().unwrap().passkey_logs.clone();
        saved.hosted_mut().unwrap().passkey_logs.clear();
        assert_eq!(check(&saved, &start(&g), &[], 20).unwrap_err().code, "grant_passkey_log", "none pinned");
        saved.hosted_mut().unwrap().passkey_logs = pinned;
        assert_eq!(check(&saved, &start(&g), &[], 20), Ok(()));
        let r = revoke(&g, &g.delegation, Running::Finish, 30, &laptop);
        let dir = super::super::scratch("run-grant-passkey");
        let forged = GrantRevoke { passkey: Some(laptop.sign("other")), ..r.clone() };
        assert!(!keep(&dir, &saved, &[forged], 30).unwrap());
        assert!(keep(&dir, &saved, std::slice::from_ref(&r), 30).unwrap());
        for g in [&g, &by_phone] {
            assert_eq!(check(&saved, &start(g), &read_kept(&dir).unwrap(), 40).unwrap_err().code, "grant_revoked");
        }
        // The revoke's passkey removed since: still revoked by what was kept.
        let log = saved.hosted_mut().unwrap().passkey_logs.get_mut("acct1").unwrap();
        let e = log.events[0].removal(35, "reset").placed_after(log.events.last());
        log.events.push(e);
        let kept = read_kept(&dir).unwrap();
        assert_eq!(check(&saved, &start(&by_phone), &kept, 40).unwrap_err().code, "grant_revoked");
        // A paused box that pulls the revoke only now, after its passkey
        // was removed, still keeps it: it's checked at its own time (30).
        let paused = super::super::scratch("run-grant-passkey-paused");
        assert!(keep(&paused, &saved, std::slice::from_ref(&r), 40).unwrap());
        let kept = read_kept(&paused).unwrap();
        assert_eq!(check(&saved, &start(&by_phone), &kept, 40).unwrap_err().code, "grant_revoked");
        // One dated after the removal isn't.
        let late = revoke(&g, &g.delegation, Running::Finish, 36, &laptop);
        assert!(!late.signed_for(&d.owner, &signers(&saved, &owners(&saved).unwrap()), 40));
        assert_eq!(check(&saved, &start(&g), &[], 40).unwrap_err().code, "grant_passkey", "its passkey removed");
    }
}
