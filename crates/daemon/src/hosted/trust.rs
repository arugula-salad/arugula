//! What a hosted machine (M180) keeps of control's enrollment, checked:
//! [`saved_from`], at enrollment (the hosted crate's `enroll`) and at each
//! refresh (`control.rs`). It stays in the base with the runs it gates
//! ([`super::runs`]), whose tests enroll a machine with it.

use anyhow::{Context, ensure};
use arugula_control_wire::hosted;
use arugula_e2e::{Cert, DeviceKeys, Kind, Trust, cert::verify_hex, hosted::Owner};
use std::collections::BTreeMap;

use arugula_e2e::passkey::{Log, Origins, check_chain, extends};
use tracing::warn;

use crate::control::{HostedPin, InTeam, MachineKind, Purpose, Saved};

/// What a hosted machine keeps of control's [`hosted::Enrollment`], checked:
/// its certificate is for its own keys and signed with the key the
/// delegation names, and the two name each other. The rest is control's
/// word (Arugula #2308, decided in #2305: control is the anchor): the
/// delegation, whoever signed it, which a box no longer checks against the
/// project owners' devices, and the project's team, its roster and whether
/// it's locked. The project, team and account can't change, and a refresh
/// can't swap the certificate, so it can't move a box between delegations.
///
/// Control's word that an owner's delegation ended is kept (the earliest
/// heard), and a refresh never takes it away; control sends it for one an
/// owner revoked too, from the earliest revoke. Owners' own signed revokes
/// of a delegation aren't held: nothing here can check a device's
/// signature now. A delegation control made itself (aru-141,
/// [`Delegation::made_by_control`]) holds no ends either.
///
/// Who gets in is the project's people, with control's machine tokens: a
/// team's owners and editors as the owner, its viewers as viewers
/// (`crate::control::Enrolled::build`).
///
/// [`Delegation::made_by_control`]: arugula_e2e::hosted::Delegation::made_by_control
pub fn saved_from(got: hosted::Enrollment, keys: &DeviceKeys, prev: Option<&Saved>) -> anyhow::Result<Saved> {
    let hosted::Enrollment {
        url,
        cert,
        delegation,
        closed,
        team,
        roster,
        trust,
        locked,
        passkey_logs: got_passkey_logs,
        passkey_origins: got_passkey_origins,
        purpose,
        ..
    } = got;
    ensure!(cert.device == keys.id(), "control sent a certificate for another key");
    cert.check_form()?;
    ensure!(
        delegation.well_formed()
            && cert.project == delegation.project
            && cert.owner == delegation.owner
            && cert.delegation == delegation.id(),
        "the certificate and the delegation don't name each other"
    );
    ensure!(
        verify_hex(&delegation.key, cert.body().as_bytes(), &cert.sig),
        "the certificate isn't signed with the delegation's key"
    );
    if let Some(p) = prev.and_then(|p| p.hosted()) {
        ensure!(p.cert == cert, "control sent another certificate for this machine");
    }
    // Control's own (aru-141): no ends to hold for it.
    let by_control = delegation.made_by_control();
    // Control's word that the delegation ended: the earliest heard, held.
    let held_closed = prev.and_then(|p| p.hosted()).map_or(&[][..], |h| h.closed.as_slice());
    let closed: Vec<_> = closed
        .iter()
        .chain(held_closed)
        .filter(|c| !by_control && c.closes(&delegation))
        .min_by_key(|c| c.at)
        .cloned()
        .into_iter()
        .collect();
    let (account, trust, team) = match delegation.owner() {
        Some(Owner::Team(id)) => {
            let pin = team.context("a team's project came without its team")?;
            ensure!(pin.team == id, "the project's team isn't the delegation's");
            if let Some(p) = prev {
                ensure!(p.team_pin() == Some(&pin), "control changed this machine's team");
            }
            let r = roster.context("a team's project came without its roster")?;
            ensure!(r.team == pin.team && r.well_formed(), "the team's roster isn't well formed");
            let trust = Trust { account: pin.founder.clone(), root: pin.founder_root.clone() };
            let team = InTeam { pin, roster: Some(r), names: Default::default(), locked };
            (team.pin.founder.clone(), trust, Some(team))
        }
        Some(Owner::Account(id)) => {
            let t = trust.context("an account's project came without its account")?;
            ensure!(t.account == id, "the project's account isn't the delegation's");
            (id, t, None)
        }
        None => anyhow::bail!("the delegation names no owner"),
    };
    let (passkey_logs, passkey_origins) =
        pinned_passkeys(prev.and_then(|p| p.hosted()), got_passkey_logs, got_passkey_origins);
    let own = Cert {
        v: 1,
        account,
        device: cert.device.clone(),
        kind: Kind::Daemon,
        name: cert.name.clone(),
        noise: cert.noise.clone(),
        sign: cert.sign.clone(),
        created: cert.created,
        approver: String::new(),
        sig: cert.sig.clone(),
    };
    // A deploy's box (M219) or a snapshot's (M263) stays one: a refresh
    // that leaves the purpose out doesn't open the box to anyone, and one
    // that names the other makes it both (`Purpose::or`).
    let told = match purpose.as_deref() {
        Some(hosted::DEPLOY) => Purpose::Deploy,
        Some(hosted::SNAPSHOT) => Purpose::Snapshot,
        _ => Purpose::People,
    };
    let purpose = prev.and_then(|p| p.hosted()).map_or(Purpose::People, |h| h.purpose).or(told);
    Ok(Saved {
        url: url.trim_end_matches('/').to_owned(),
        root: crate::control::Root::Pinned(trust),
        cert: own,
        certs: vec![],
        revocations: vec![],
        kind: MachineKind::Hosted(HostedPin { cert, delegation, closed, purpose, team, passkey_logs, passkey_origins }),
        peers: Default::default(),
        shared_teams: Default::default(),
        held_teams: Default::default(),
        held_peers: Default::default(),
        login: String::new(),
        moved_at: 0,
    })
}

/// What a box pins of its people's passkeys (aru-126: a deploy's box for
/// its approval, DK4; every box for the standing grant for runs, DK6), from
/// what it held (`held`) and what control sent now:
/// - each account's passkey log, once it holds together
///   (`arugula_e2e::passkey::check_chain`), and after that only a log that
///   is the pinned one with more after it (`arugula_e2e::passkey::extends`):
///   control can't drop a removal the box saw, or swap a key; one control
///   leaves out keeps what's pinned;
/// - which origins may use each RP's passkeys: the first set control sends,
///   and since then only what every later one also says, never more.
///
/// Control could send a wrong first log, as it could send wrong
/// certificates at enrollment (aru-126: tamper-evident, not tamper-proof).
fn pinned_passkeys(
    held: Option<&HostedPin>,
    logs: Option<BTreeMap<String, Log>>,
    origins: Option<Origins>,
) -> (BTreeMap<String, Log>, Option<Origins>) {
    let mut pinned = held.map(|h| h.passkey_logs.clone()).unwrap_or_default();
    for (account, log) in logs.unwrap_or_default() {
        if log.account != account || check_chain(&log).is_err() {
            warn!(account, "hosted: a passkey log from control doesn't hold together; keeping the last");
            continue;
        }
        match pinned.get(&account) {
            Some(old) if !extends(old, &log) => {
                warn!(account, "hosted: a passkey log from control isn't the pinned one or after it; keeping the last")
            }
            _ => {
                pinned.insert(account, log);
            }
        }
    }
    let origins = match (held.and_then(|h| h.passkey_origins.as_ref()), origins) {
        (old, None) => old.cloned(),
        (None, Some(new)) => Some(new),
        (Some(old), Some(new)) => Some(
            old.iter()
                .map(|(rp, os)| {
                    let sent = new.get(rp).map(Vec::as_slice).unwrap_or_default();
                    (rp.clone(), os.iter().filter(|o| sent.contains(o)).cloned().collect::<Vec<_>>())
                })
                .filter(|(_, os)| !os.is_empty())
                .collect(),
        ),
    };
    (pinned, origins)
}

#[cfg(test)]
mod tests {
    use arugula_e2e::hosted::{Delegation, HostedCert, HostedKey};

    use super::*;

    /// An account's project with a delegation from its root device, and
    /// control's answer for the machine with `keys`.
    fn enrollment(keys: &DeviceKeys) -> (hosted::Enrollment, DeviceKeys) {
        let root = DeviceKeys::generate();
        let mut root_cert = Cert::new(&root, "acct1", Kind::Browser, "laptop");
        root_cert.sign_with(&root);
        let key = HostedKey::from_seed(&ENROLLED_KEY);
        let d = Delegation {
            project: "prj_1".into(),
            owner: "account:acct1".into(),
            key: key.public(),
            at: 1,
            by: root.id(),
            sig: String::new(),
        };
        let (noise, sign) = (hex::encode(keys.noise_public), hex::encode(keys.sign_public()));
        let mut cert = HostedCert::new(&d, "hw_1", "box", &noise, &sign, 2);
        key.sign(&mut cert);
        let got = hosted::Enrollment {
            url: "http://control/".into(),
            cert,
            delegation: d,
            revocations: vec![],
            closed: vec![],
            team: None,
            roster: None,
            certs: Default::default(),
            trust: Some(Trust { account: "acct1".into(), root: root.id() }),
            account_certs: vec![root_cert],
            account_revocations: vec![],
            locked: false,
            lock: None,
            legacy_app_children: None,
            passkey_logs: None,
            passkey_origins: None,
            purpose: None,
        };
        (got, root)
    }

    /// An owner's revoke of `d` at `at`, as `by`'s device signed one before
    /// device keys went.
    fn revoke(d: &Delegation, at: u64, by: &DeviceKeys) -> arugula_e2e::hosted::DelegationRevoke {
        let mut r = arugula_e2e::hosted::DelegationRevoke {
            project: d.project.clone(),
            delegation: d.id(),
            at,
            by: by.id(),
            sig: String::new(),
        };
        r.sig = hex::encode(by.signature(r.body().as_bytes()));
        r
    }

    /// Control's hosted key in [`enrollment`].
    const ENROLLED_KEY: [u8; 32] = [7; 32];

    /// A device approved by `by`, of `account`.
    fn approved(account: &str, by: &DeviceKeys) -> (DeviceKeys, Cert) {
        let k = DeviceKeys::generate();
        let mut c = Cert::new(&k, account, Kind::Browser, "phone");
        c.sign_with(by);
        (k, c)
    }

    /// Control's word that the delegation ended stays: the earliest heard,
    /// whatever a refresh says. What doesn't check out isn't kept.
    #[test]
    fn a_delegations_end_stays_when_control_leaves_it_out() {
        let keys = DeviceKeys::generate();
        let (got, _) = enrollment(&keys);
        let first = saved_from(got.clone(), &keys, None).unwrap();
        assert!(first.hosted().unwrap().closed.is_empty());
        let word = HostedKey::from_seed(&ENROLLED_KEY).close(&got.delegation, 30);
        let mut told = got.clone();
        told.closed = vec![word.clone(), HostedKey::generate().close(&got.delegation, 20)];
        let second = saved_from(told, &keys, Some(&first)).unwrap();
        assert_eq!(second.hosted().unwrap().closed, std::slice::from_ref(&word), "only what checks out");
        let third = saved_from(got, &keys, Some(&second)).unwrap();
        assert_eq!(
            third.hosted().unwrap().closed,
            std::slice::from_ref(&word),
            "control leaving it out changes nothing"
        );
        // And it's in the file: a restart keeps it, and a file from before
        // reads as none.
        let mut file = serde_json::to_value(&third).unwrap();
        let back: Saved = serde_json::from_value(file.clone()).unwrap();
        assert_eq!(back.hosted().unwrap().closed, [word]);
        file["hosted"].as_object_mut().unwrap().remove("closed");
        let before: Saved = serde_json::from_value(file).unwrap();
        assert!(before.hosted().unwrap().closed.is_empty());
    }

    /// DK4: a deploy's box pins its people's passkey logs and the origins
    /// control sends it, and a refresh only extends a log (one that drops a
    /// removal, or doesn't hold together, is ignored) and only takes from
    /// the origins. A deploy's approval is checked against what it pinned:
    /// a passkey removed before the box's clock, one in no log, or one used
    /// from an origin it didn't pin, doesn't apply a deploy.
    #[test]
    fn a_deploy_boxs_passkey_logs_are_pinned_and_only_extended() {
        use arugula_e2e::{
            deploy::{ApplyRefusal, Approval, Decision, Operation, Pinned, check_apply},
            passkey::{Assertion, Change, Draft, EDDSA, NO_AAGUID, Refusal, origins_of_sites},
        };
        use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};
        use sha2::{Digest as _, Sha256};
        // A passkey here is an Ed25519 key like a device's.
        struct Pk(DeviceKeys, String);
        let pk = |n: u8| Pk(DeviceKeys::generate(), B64.encode([n; 16]));
        let add = |log: &mut Log, k: &Pk, at: u64| {
            let e = Draft {
                account: "acct1".into(),
                event: Change::Added,
                credential: k.1.clone(),
                rp: "control.test".into(),
                alg: EDDSA,
                key: k.0.sign_public().to_vec(),
                aaguid: NO_AAGUID.into(),
                at,
                by: "signup".into(),
            }
            .after(log.events.last());
            log.events.push(e);
        };
        let sign = |k: &Pk, a: &Approval, origin: &str| {
            let cd =
                serde_json::json!({ "type": "webauthn.get", "challenge": a.passkey_challenge(), "origin": origin })
                    .to_string();
            let mut data = Sha256::digest(b"control.test").to_vec();
            data.extend_from_slice(&[0x05, 0, 0, 0, 0]);
            let mut msg = data.clone();
            msg.extend_from_slice(&Sha256::digest(cd.as_bytes()));
            Assertion {
                id: k.1.clone(),
                client_data_json: B64.encode(cd.as_bytes()),
                authenticator_data: B64.encode(&data),
                signature: B64.encode(k.0.signature(&msg)),
            }
        };
        let (k1, k2) = (pk(1), pk(2));
        let mut log = Log { account: "acct1".into(), ..Default::default() };
        add(&mut log, &k1, 100);
        add(&mut log, &k2, 200);
        let mut origins = origins_of_sites(["https://control.test"]);
        origins.get_mut("control.test").unwrap().push("https://app.test".into());

        let keys = DeviceKeys::generate();
        let (mut got, _) = enrollment(&keys);
        got.purpose = Some(hosted::DEPLOY.into());
        got.passkey_logs = Some([("acct1".to_owned(), log.clone())].into());
        got.passkey_origins = Some(origins.clone());
        let first = saved_from(got.clone(), &keys, None).unwrap();
        let pin = |s: &Saved| s.hosted().cloned().unwrap();
        assert_eq!(pin(&first).passkey_logs["acct1"], log);
        assert_eq!(pin(&first).passkey_origins, Some(origins.clone()));

        let op = Operation {
            project: "prj_1".into(),
            environment: "env_1".into(),
            environment_name: "production".into(),
            plan: "ab".repeat(32),
            source_kind: "commit".into(),
            source_ref: "deadbeef".into(),
            source_where: "acme/app".into(),
            planned: "ef".repeat(32),
        };
        let a = Approval::v2("dep_1", &op, "acct1", Decision::Once, 2_000);
        // As `arugulad-work`'s `deploy::check` does.
        let check = |s: &Saved, k: &Pk, origin: &str| {
            let owners = super::super::runs::owners(s).unwrap();
            let h = pin(s);
            let origins = h.passkey_origins.clone().unwrap_or_default();
            let pinned = Pinned { owners: &owners, passkey_logs: &h.passkey_logs, origins: &origins };
            check_apply(&a, &op, "dep_1", &pinned, Some(&sign(k, &a, origin)), None, 1_000)
        };
        assert_eq!(check(&first, &k1, "https://control.test"), Ok(()));
        assert_eq!(check(&first, &k2, "https://app.test"), Ok(()), "your machines page's origin, pinned");
        assert_eq!(check(&first, &pk(9), "https://control.test"), Err(ApplyRefusal::Passkey(Some(Refusal::NotLive))));
        assert_eq!(
            check(&first, &k1, "https://evil.test"),
            Err(ApplyRefusal::Passkey(Some(Refusal::Origin))),
            "an origin it didn't pin"
        );

        // k1 removed at 300: the refresh extends the log.
        let mut removed = log.clone();
        let e = removed.events[0].removal(300, "reset").placed_after(removed.events.last());
        removed.events.push(e);
        got.passkey_logs = Some([("acct1".to_owned(), removed.clone())].into());
        let second = saved_from(got.clone(), &keys, Some(&first)).unwrap();
        assert_eq!(pin(&second).passkey_logs["acct1"], removed);
        assert_eq!(check(&second, &k1, "https://control.test"), Err(ApplyRefusal::Passkey(Some(Refusal::NotLive))));
        // Control sends the log from before the removal, one that dropped
        // it and added a key, and one that doesn't hold together: the box
        // keeps what it pinned.
        let mut swapped = log.clone();
        add(&mut swapped, &pk(3), 300);
        let mut broken = removed.clone();
        broken.events[1].at = 50;
        for bad in [log.clone(), swapped, broken] {
            got.passkey_logs = Some([("acct1".to_owned(), bad)].into());
            let s = saved_from(got.clone(), &keys, Some(&second)).unwrap();
            assert_eq!(pin(&s).passkey_logs["acct1"], removed);
            assert!(check(&s, &k1, "https://control.test").is_err());
        }
        // A control that leaves them out keeps them; origins only shrink.
        got.passkey_logs = None;
        got.passkey_origins = Some(origins_of_sites(["https://control.test", "https://more.test"]));
        let third = saved_from(got.clone(), &keys, Some(&second)).unwrap();
        assert_eq!(pin(&third).passkey_logs["acct1"], removed);
        assert_eq!(pin(&third).passkey_origins, Some(origins_of_sites(["https://control.test"])));
        assert_eq!(
            check(&third, &k2, "https://app.test"),
            Err(ApplyRefusal::Passkey(Some(Refusal::Origin))),
            "taken away for good"
        );
        assert_eq!(check(&third, &k2, "https://control.test"), Ok(()));
        // A box that pinned none refuses.
        let mut none = got.clone();
        none.passkey_origins = None;
        let bare = saved_from(none, &keys, None).unwrap();
        assert_eq!(check(&bare, &k2, "https://control.test"), Err(ApplyRefusal::PasskeyLog));
    }

    /// A team's project: owner `o` (who signs the delegation and the
    /// roster), editor `e`, and `e`'s phone, approved by `e`'s laptop.
    struct Team {
        got: hosted::Enrollment,
        o: DeviceKeys,
        e: DeviceKeys,
    }

    fn team(keys: &DeviceKeys) -> Team {
        use arugula_e2e::team::{Member, Roster, TeamPin, TeamRole};
        let device = |account: &str| {
            let k = DeviceKeys::generate();
            let mut c = Cert::new(&k, account, Kind::Browser, "laptop");
            c.sign_with(&k);
            (k, c)
        };
        let ((o, o_cert), (e, e_cert)) = (device("o"), device("e"));
        let (_, phone) = approved("e", &e);
        let member =
            |a: &str, c: &Cert, role| Member { account: a.into(), root: c.device.clone(), role, name: a.into() };
        let mut roster = Roster {
            v: 1,
            team: "t1".into(),
            name: "Acme".into(),
            version: 1,
            at: 1,
            members: vec![member("o", &o_cert, TeamRole::Owner), member("e", &e_cert, TeamRole::Editor)],
            spent: vec![],
            redeem: None,
            by: String::new(),
            sig: String::new(),
        };
        roster.sign_with(&o);
        let key = HostedKey::generate();
        let d = Delegation {
            project: "prj_1".into(),
            owner: "team:t1".into(),
            key: key.public(),
            at: 1,
            by: o.id(),
            sig: String::new(),
        };
        let (noise, sign) = (hex::encode(keys.noise_public), hex::encode(keys.sign_public()));
        let mut cert = HostedCert::new(&d, "hw_1", "box", &noise, &sign, 2);
        key.sign(&mut cert);
        let got = hosted::Enrollment {
            url: "http://control".into(),
            cert,
            delegation: d,
            revocations: vec![],
            closed: vec![],
            team: Some(TeamPin { team: "t1".into(), founder: "o".into(), founder_root: o_cert.device.clone() }),
            roster: Some(roster),
            certs: [("o".to_owned(), (vec![o_cert], vec![])), ("e".to_owned(), (vec![e_cert, phone.clone()], vec![]))]
                .into_iter()
                .collect(),
            trust: None,
            account_certs: vec![],
            account_revocations: vec![],
            locked: false,
            lock: None,
            legacy_app_children: None,
            passkey_logs: None,
            passkey_origins: None,
            purpose: None,
        };
        Team { got, o, e }
    }

    /// A team's hosted machine holds the team's lock as ordinary team
    /// machines do: as control says (aru-141, Arugula #1005), whether an
    /// owner's device signed it or not, and an editor's signed word doesn't
    /// say otherwise.
    #[test]
    fn a_hosted_machine_holds_its_teams_lock() {
        use arugula_e2e::team::TeamLock;
        let keys = DeviceKeys::generate();
        let Team { got, o, e, .. } = team(&keys);
        let lock = |locked, at, by: &DeviceKeys| {
            let mut l = TeamLock { team: "t1".into(), locked, version: 1, at, by: String::new(), sig: String::new() };
            l.sign_with(by);
            l
        };
        let first = saved_from(got.clone(), &keys, None).unwrap();
        assert!(!first.team().unwrap().locked);
        let mut locked = got.clone();
        (locked.locked, locked.lock) = (true, Some(lock(true, 10, &o)));
        let second = saved_from(locked, &keys, Some(&first)).unwrap();
        assert!(second.team().unwrap().locked, "an owner's lock");
        let third = saved_from(got.clone(), &keys, Some(&second)).unwrap();
        assert!(!third.team().unwrap().locked, "control unlocks it");
        let mut by_control = got.clone();
        (by_control.locked, by_control.lock) = (true, Some(lock(false, 20, &e)));
        assert!(saved_from(by_control, &keys, Some(&third)).unwrap().team().unwrap().locked, "control locks it");
    }

    /// #672: what a box is for only closes, refresh by refresh: a people's
    /// box told it's a deploy's becomes one and stays one when told nothing
    /// or told it's a snapshot's (then it's both); a snapshot's told it's a
    /// deploy's is both too, and nobody gets in from then on; both never
    /// opens. The flags written say the same as the code before wrote.
    #[test]
    fn a_boxs_purpose_only_closes_refresh_by_refresh() {
        let keys = DeviceKeys::generate();
        let (got, _) = enrollment(&keys);
        let told = |p: Option<&str>| hosted::Enrollment { purpose: p.map(str::to_owned), ..got.clone() };
        let refresh = |prev: &Saved, p: Option<&str>| saved_from(told(p), &keys, Some(prev)).unwrap();
        let flags = |s: &Saved| {
            let v = serde_json::to_value(s).unwrap();
            (v["hosted"]["deploy"].as_bool().unwrap_or(false), v["hosted"]["builder"].as_bool().unwrap_or(false))
        };
        let people = saved_from(told(None), &keys, None).unwrap();
        assert_eq!((people.purpose(), flags(&people)), (Some(Purpose::People), (false, false)));
        // Deploy, told nothing, then told snapshot.
        let deploy = refresh(&people, Some(hosted::DEPLOY));
        assert_eq!((deploy.purpose(), flags(&deploy)), (Some(Purpose::Deploy), (true, false)));
        assert_eq!(refresh(&deploy, None).purpose(), Some(Purpose::Deploy));
        assert_eq!(refresh(&deploy, Some("people")).purpose(), Some(Purpose::Deploy));
        let both = refresh(&deploy, Some(hosted::SNAPSHOT));
        assert_eq!((both.purpose(), flags(&both)), (Some(Purpose::Both), (true, true)));
        // Snapshot, told nothing, then told deploy: both, from then on.
        let snapshot = refresh(&people, Some(hosted::SNAPSHOT));
        assert_eq!((snapshot.purpose(), flags(&snapshot)), (Some(Purpose::Snapshot), (false, true)));
        assert_eq!(refresh(&snapshot, None).purpose(), Some(Purpose::Snapshot));
        let closed = refresh(&snapshot, Some(hosted::DEPLOY));
        assert_eq!((closed.purpose(), flags(&closed)), (Some(Purpose::Both), (true, true)));
        for p in [None, Some(hosted::DEPLOY), Some(hosted::SNAPSHOT)] {
            assert_eq!(refresh(&closed, p).purpose(), Some(Purpose::Both), "{p:?}");
            assert_eq!(refresh(&both, p).purpose(), Some(Purpose::Both), "{p:?}");
        }
        // A file with both flags, from the code before, reads as both.
        let mut v = serde_json::to_value(&deploy).unwrap();
        v["hosted"]["builder"] = true.into();
        let read: Saved = serde_json::from_value(v).unwrap();
        assert_eq!(read.purpose(), Some(Purpose::Both));
        assert_eq!(refresh(&read, None).purpose(), Some(Purpose::Both));
    }

    #[test]
    fn what_a_hosted_machine_keeps_checks_out() {
        let keys = DeviceKeys::generate();
        let (got, root) = enrollment(&keys);
        let saved = saved_from(got.clone(), &keys, None).unwrap();
        assert_eq!((saved.url.as_str(), saved.cert.device.as_str()), ("http://control", keys.id().as_str()));
        assert_eq!(saved.cert.account, "acct1");
        assert!(saved.is_hosted());
        // No device's certificate is kept (Arugula #2308).
        assert!(saved.certs.is_empty() && saved.revocations.is_empty());
        // And again on a refresh.
        assert!(saved_from(got.clone(), &keys, Some(&saved)).is_ok());
        // Another key's certificate, one not signed by the delegation's
        // key, another delegation at a refresh.
        assert!(saved_from(got.clone(), &DeviceKeys::generate(), None).is_err());
        let mut bad = got.clone();
        bad.cert.sig = "00".repeat(64);
        assert!(saved_from(bad, &keys, None).is_err());
        let (other, _) = enrollment(&keys);
        assert!(saved_from(other, &keys, Some(&saved)).is_err());
        let _ = root;
    }

    /// `got` under a delegation control made itself (aru-141): unsigned,
    /// `by: "control"`, with control's hosted `key`, and the machine's
    /// certificate made under it.
    fn under_control(mut got: hosted::Enrollment, keys: &DeviceKeys, key: &HostedKey) -> hosted::Enrollment {
        let d = Delegation {
            project: got.delegation.project.clone(),
            owner: got.delegation.owner.clone(),
            key: key.public(),
            at: 1,
            by: arugula_e2e::hosted::BY_CONTROL.into(),
            sig: String::new(),
        };
        let (noise, sign) = (hex::encode(keys.noise_public), hex::encode(keys.sign_public()));
        let mut cert = HostedCert::new(&d, "hw_1", "box", &noise, &sign, 2);
        key.sign(&mut cert);
        got.cert = cert;
        got.delegation = d;
        got
    }

    /// A delegation control made itself (#1015) is taken, for an account's
    /// project and a team's, though no owner signed it; owners' revokes of
    /// it and control's word that it ended aren't held, then or at a
    /// refresh. The certificate must still be made under it and signed with
    /// its key, and a refresh can't swap it for an owner's.
    #[test]
    fn a_hosted_box_takes_a_delegation_control_made() {
        let keys = DeviceKeys::generate();
        let key = HostedKey::generate();
        let (account, root) = enrollment(&keys);
        let mut got = under_control(account.clone(), &keys, &key);
        got.revocations = vec![revoke(&got.delegation, 5, &root)];
        got.closed = vec![key.close(&got.delegation, 6)];
        let first = saved_from(got.clone(), &keys, None).expect("an account's project");
        let pin = first.hosted().unwrap();
        assert!(pin.delegation.made_by_control());
        assert!(pin.closed.is_empty(), "nothing held that would end it");
        assert_eq!(first.cert.account, "acct1");
        let again = saved_from(got.clone(), &keys, Some(&first)).expect("a refresh");
        assert!(again.hosted().unwrap().closed.is_empty());

        let t = team(&keys);
        let saved = saved_from(under_control(t.got, &keys, &key), &keys, None).expect("a team's project");
        assert!(saved.team().is_some_and(|t| t.roster.is_some()));

        // Still checked: a certificate signed with another key, or made
        // under another delegation.
        let mut bad = got.clone();
        HostedKey::generate().sign(&mut bad.cert);
        let e = saved_from(bad, &keys, None).expect_err("another key");
        assert!(e.to_string().contains("isn't signed with the delegation's key"), "{e}");
        let mut other = got.clone();
        other.delegation.at = 2;
        let e = saved_from(other, &keys, None).expect_err("another delegation");
        assert!(e.to_string().contains("don't name each other"), "{e}");

        // A refresh can't move a box between an owner's delegation and
        // control's, either way.
        assert!(saved_from(account.clone(), &keys, Some(&first)).is_err());
        let owners = saved_from(account, &keys, None).unwrap();
        assert!(saved_from(got, &keys, Some(&owners)).is_err());
    }

    /// An owner's delegation is control's word too (Arugula #2308, decided
    /// in #2305): one a stranger signed for an account's project, or a
    /// team's editor for a team's, is taken, as a box can't check a
    /// device's signature now. Owners' own revokes of it aren't held;
    /// control's word that it ended is.
    #[test]
    fn an_owners_delegation_is_taken_on_controls_word() {
        let keys = DeviceKeys::generate();
        let resign = |mut got: hosted::Enrollment, by: &DeviceKeys, key: &HostedKey| {
            got.delegation.key = key.public();
            got.delegation.by = by.id();
            got.delegation.sig = hex::encode(by.signature(got.delegation.body().as_bytes()));
            let (noise, sign) = (hex::encode(keys.noise_public), hex::encode(keys.sign_public()));
            let mut cert = HostedCert::new(&got.delegation, "hw_1", "box", &noise, &sign, 2);
            key.sign(&mut cert);
            got.cert = cert;
            got
        };
        let key = HostedKey::from_seed(&ENROLLED_KEY);
        let (got, root) = enrollment(&keys);
        let stranger = DeviceKeys::generate();
        let taken = saved_from(resign(got.clone(), &stranger, &key), &keys, None).expect("a stranger signed it");
        assert!(!taken.hosted().unwrap().delegation.made_by_control());

        let mut told = got.clone();
        told.revocations = vec![revoke(&got.delegation, 5, &root)];
        told.closed = vec![key.close(&got.delegation, 6)];
        let held = saved_from(told, &keys, None).unwrap();
        assert_eq!(held.hosted().unwrap().closed.len(), 1);
        let mut file = serde_json::to_value(&held).unwrap();
        assert!(file["hosted"].get("revocations").is_none(), "no owner's revoke is held");
        // A file from before that held one reads without it.
        file["hosted"]["revocations"] = serde_json::to_value(&got.revocations).unwrap();
        assert!(serde_json::from_value::<Saved>(file).is_ok());

        let t = team(&keys);
        let r = saved_from(resign(t.got, &t.e, &HostedKey::generate()), &keys, None).expect("an editor signed it");
        assert!(r.team().is_some_and(|t| t.roster.is_some()));
    }
}
