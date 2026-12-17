//! Hosted machines (M178): `arugulad` in a box the operator runs, enrolled
//! into one project by control under that project's delegation. Design in
//! docs/control-e2e.md, "Hosted machines: a project's delegation", and
//! "Control enrolls hosted machines under a project delegation" (aru-095).
//!
//! A project's [`Delegation`] says control may enroll hosted machines into
//! it: it names control's hosted key. An owner's device signed it once;
//! since aru-141 control may make one itself ([`Delegation::made_by_control`]),
//! and a box takes either on control's word (Arugula #2308): nothing checks
//! a device's signature on one now (#2334). Control signs each box's
//! certificate with that key ([`HostedCert`]), scoped to the project and the
//! workspace. An owner's revoke ([`DelegationRevoke`]) is kept as control
//! stores it.
//!
//! **A revoked delegation stays revoked** (aru-095). Control judges a revoke
//! once, as it arrives. From then on it says the delegation ended
//! ([`DelegationClosed`]), signed with the key the delegation names: the
//! delegate giving up what it was given, which needs nobody's authority and
//! only ever makes an answer a refusal.
//!
//! What's signed is a fixed line format, as for certificates:
//!
//! ```text
//! arugula project delegation v1
//! project <prj_ id>
//! owner team:<id>|account:<id>
//! key <control's hosted key, ed25519 hex>
//! at <ms>
//! by <device id>
//! ```
//!
//! ```text
//! arugula project delegation revoke v1
//! project <prj_ id>
//! delegation <delegation id>
//! at <ms>
//! by <device id>
//! ```
//!
//! ```text
//! arugula project delegation closed v1
//! project <prj_ id>
//! delegation <delegation id>
//! at <ms>
//! ```
//!
//! ```text
//! arugula hosted machine v1
//! project <prj_ id>
//! owner team:<id>|account:<id>
//! workspace <hw_ id>
//! delegation <delegation id>
//! device <id>
//! name <text>
//! noise <hex>
//! sign <hex>
//! created <ms>
//! ```

use anyhow::ensure;
use ed25519_dalek::{Signer, SigningKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    Cert, Revocation, Trust,
    cert::verify_hex,
    keys::{device_id, hex32},
    team::{AccountCerts, Roster, TeamRole},
};

/// What a client calls such a machine, wherever it shows one: true of any
/// VM, because whoever runs it can read its memory.
pub const LABEL: &str = "Hosted · operator can read";

/// Who a project belongs to: a team, or one account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    Team(String),
    Account(String),
}

impl Owner {
    /// `team:<id>` or `account:<id>`, as signed.
    pub fn parse(s: &str) -> Option<Self> {
        let (kind, id) = s.split_once(':')?;
        if !token(id) {
            return None;
        }
        match kind {
            "team" => Some(Owner::Team(id.into())),
            "account" => Some(Owner::Account(id.into())),
            _ => None,
        }
    }

    pub fn as_string(&self) -> String {
        match self {
            Owner::Team(t) => format!("team:{t}"),
            Owner::Account(a) => format!("account:{a}"),
        }
    }
}

fn token(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn plain(s: &str, max: usize) -> bool {
    !s.is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

/// Control may enroll hosted machines into `project` with `key`, until it's
/// revoked: an owner's device's word once, or control's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Delegation {
    pub project: String,
    /// `team:<id>` or `account:<id>`: the project's owner, as the signing
    /// device saw it.
    pub owner: String,
    /// Control's hosted key (Ed25519, hex): what signs the machines.
    pub key: String,
    pub at: u64,
    /// The signing device.
    pub by: String,
    pub sig: String,
}

impl Delegation {
    pub fn body(&self) -> String {
        format!(
            "arugula project delegation v1\nproject {}\nowner {}\nkey {}\nat {}\nby {}\n",
            self.project, self.owner, self.key, self.at, self.by
        )
    }

    /// What names it: the first 16 bytes of SHA-256 over its body, hex.
    pub fn id(&self) -> String {
        hex::encode(&Sha256::digest(self.body().as_bytes())[..16])
    }

    pub fn owner(&self) -> Option<Owner> {
        Owner::parse(&self.owner)
    }

    pub fn well_formed(&self) -> bool {
        token(&self.project) && self.owner().is_some() && hex32(&self.key).is_ok() && token(&self.by)
    }

    /// Made by control itself, unsigned, for a project with no owner's
    /// live delegation (aru-141): `by` is [`BY_CONTROL`]. A box takes it on
    /// control's word; no owner signed it, so no owner's revoke ends it.
    pub fn made_by_control(&self) -> bool {
        self.by == BY_CONTROL
    }
}

/// [`Delegation::by`] for one control made itself (aru-141).
pub const BY_CONTROL: &str = "control";

/// A delegation taken back: control may enroll nothing more under it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DelegationRevoke {
    pub project: String,
    /// The delegation's [`Delegation::id`].
    pub delegation: String,
    pub at: u64,
    pub by: String,
    pub sig: String,
}

impl DelegationRevoke {
    pub fn body(&self) -> String {
        format!(
            "arugula project delegation revoke v1\nproject {}\ndelegation {}\nat {}\nby {}\n",
            self.project, self.delegation, self.at, self.by
        )
    }
}

/// Control's own word that a delegation ended, signed with the key the
/// delegation names. `at` is control's clock, or the earliest revoke's own
/// time when that's before it. Control sends it beside the revokes it took.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DelegationClosed {
    pub project: String,
    /// The delegation's [`Delegation::id`].
    pub delegation: String,
    pub at: u64,
    pub sig: String,
}

impl DelegationClosed {
    pub fn body(&self) -> String {
        format!(
            "arugula project delegation closed v1\nproject {}\ndelegation {}\nat {}\n",
            self.project, self.delegation, self.at
        )
    }

    /// It ends `d`, signed with the key `d` names.
    pub fn closes(&self, d: &Delegation) -> bool {
        self.at <= MAX_TIME
            && self.project == d.project
            && self.delegation == d.id()
            && verify_hex(&d.key, self.body().as_bytes(), &self.sig)
    }
}

/// The largest time these papers take, 2^53 - 1: the browser reads a JSON
/// number as a double, and signs and checks the digits it makes of it.
pub const MAX_TIME: u64 = (1 << 53) - 1;

/// A time as these papers read one, here and in the browser's copy
/// (`hosted.ts`): a JSON number whose value is a non-negative integer no larger
/// than [`MAX_TIME`], however it's written (`2500`, `2500.0`, `2.5e3`). A page
/// has only the value to go by, and the signed body says it in plain digits.
pub fn read_time(v: &serde_json::Value) -> Option<u64> {
    let t = match v.as_u64() {
        Some(t) => t,
        None => {
            let f = v.as_f64()?;
            if f.fract() != 0.0 || f < 0.0 || f > MAX_TIME as f64 {
                return None;
            }
            f as u64
        }
    };
    (t <= MAX_TIME).then_some(t)
}

/// `v` as a `T`, its `field` in plain digits if it reads as a time.
fn with_time<T: serde::de::DeserializeOwned>(v: &serde_json::Value, field: &str) -> serde_json::Result<T> {
    let mut v = v.clone();
    if let Some(t) = read_time(&v[field])
        && let Some(o) = v.as_object_mut()
    {
        o.insert(field.to_owned(), t.into());
    }
    serde_json::from_value(v)
}

/// A machine's certificate as a directory or an enrollment lists it.
pub fn read_cert(v: &serde_json::Value) -> serde_json::Result<HostedCert> {
    with_time(v, "created")
}

/// A delegation as a directory or an enrollment lists it.
pub fn read_delegation(v: &serde_json::Value) -> serde_json::Result<Delegation> {
    with_time(v, "at")
}

/// The entries of a list of revokes or closures that read, each on its own:
/// one that doesn't, or whose `at` isn't a time ([`read_time`]), is left out,
/// and takes nothing else with it. What isn't a list is none. The browser's
/// copy reads a list the same way (`hosted.ts`).
pub fn entries<T: serde::de::DeserializeOwned>(list: &serde_json::Value) -> Vec<T> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter(|e| read_time(&e["at"]).is_some())
        .filter_map(|e| with_time(e, "at").ok())
        .collect()
}

/// [`entries`], for a field of a type that comes over the wire.
pub fn read_entries<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    Ok(entries(&serde_json::Value::deserialize(d)?))
}

/// What a directory entry's `hosted` says of how its delegation ended: the
/// revokes control took and its own word, as a CLI and a daemon read them.
pub fn ends_listed(hosted: &serde_json::Value) -> (Vec<DelegationRevoke>, Vec<DelegationClosed>) {
    (entries(&hosted["revocations"]), entries(&hosted["closed"]))
}

/// Control's hosted key: it signs hosted machines' certificates, public
/// previews' grants (M187, [`crate::preview`]) and the end of a delegation
/// ([`DelegationClosed`]), each under a first line of its own, and nothing
/// else. A delegation names its public half.
pub struct HostedKey(SigningKey);

impl HostedKey {
    pub fn generate() -> Self {
        Self(SigningKey::from_bytes(&crate::random()))
    }

    pub fn from_seed(seed: &[u8; 32]) -> Self {
        Self(SigningKey::from_bytes(seed))
    }

    pub fn seed(&self) -> [u8; 32] {
        self.0.to_bytes()
    }

    /// Its public half, hex: what a delegation names.
    pub fn public(&self) -> String {
        hex::encode(self.0.verifying_key().to_bytes())
    }

    pub fn sign(&self, cert: &mut HostedCert) {
        cert.sig = hex::encode(self.0.sign(cert.body().as_bytes()).to_bytes());
    }

    /// Its word that `d` ended at `at`.
    pub fn close(&self, d: &Delegation, at: u64) -> DelegationClosed {
        let mut c = DelegationClosed { project: d.project.clone(), delegation: d.id(), at, sig: String::new() };
        c.sig = hex::encode(self.0.sign(c.body().as_bytes()).to_bytes());
        c
    }

    /// An Ed25519 signature over `body`, which starts with a first line of
    /// its own (`crate::preview`'s grant).
    pub(crate) fn sign_bytes(&self, body: &[u8]) -> [u8; 64] {
        self.0.sign(body).to_bytes()
    }
}

/// A hosted machine's certificate: its keys, the project and workspace it
/// belongs to, and the delegation it was enrolled under, signed with the
/// key that delegation names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HostedCert {
    pub project: String,
    pub owner: String,
    /// The hosted workspace (`hw_…`) the box is.
    pub workspace: String,
    pub delegation: String,
    pub device: String,
    pub name: String,
    pub noise: String,
    pub sign: String,
    pub created: u64,
    #[serde(default)]
    pub sig: String,
}

impl HostedCert {
    /// Unsigned, for the machine whose public keys these are, under `d`.
    pub fn new(d: &Delegation, workspace: &str, name: &str, noise: &str, sign: &str, created: u64) -> Self {
        let device = match (hex32(noise), hex32(sign)) {
            (Ok(n), Ok(s)) => device_id(&n, &s),
            _ => String::new(),
        };
        Self {
            project: d.project.clone(),
            owner: d.owner.clone(),
            workspace: workspace.into(),
            delegation: d.id(),
            device,
            name: name.into(),
            noise: noise.into(),
            sign: sign.into(),
            created,
            sig: String::new(),
        }
    }

    pub fn body(&self) -> String {
        format!(
            "arugula hosted machine v1\nproject {}\nowner {}\nworkspace {}\ndelegation {}\ndevice {}\nname {}\nnoise {}\nsign {}\ncreated {}\n",
            self.project,
            self.owner,
            self.workspace,
            self.delegation,
            self.device,
            self.name,
            self.noise,
            self.sign,
            self.created
        )
    }

    /// Well formed, with an id that matches its keys. Says nothing about
    /// the signature.
    pub fn check_form(&self) -> anyhow::Result<()> {
        ensure!(token(&self.project) && token(&self.workspace) && token(&self.delegation), "bad ids");
        ensure!(Owner::parse(&self.owner).is_some(), "bad owner");
        ensure!(plain(&self.name, 64), "a machine name is 1 to 64 characters, none of them control characters");
        let (noise, sign) = (hex32(&self.noise)?, hex32(&self.sign)?);
        ensure!(device_id(&noise, &sign) == self.device, "device id doesn't match its keys");
        Ok(())
    }

    pub fn noise_key(&self) -> [u8; 32] {
        hex32(&self.noise).unwrap_or_default()
    }
}

/// What the machine signs with its own key when it enrolls: that it holds
/// the key, at about this time, for this enrollment (`credential` is the
/// SHA-256, hex, of the ticket or sandbox id it enrolls with, so the proof
/// can't be moved to another enrollment, and the credential itself isn't
/// in it).
pub fn enroll_proof_body(credential: &str, noise: &str, sign: &str, ms: u64) -> String {
    format!("arugula hosted enroll v1\nenrollment {credential}\nnoise {noise}\nsign {sign}\nat {ms}\n")
}

/// A project's people, as a box pinned them: for a team's, the team's
/// roster control sent; for an account's, that account. What a deploy's
/// approval and a standing grant are checked against (who's an owner), with
/// the owners' passkey logs ([`crate::deploy::Pinned`]). The certificates
/// beside them are no longer read: no device signs for a project now
/// (#1007, #2334).
pub enum Owners<'a> {
    Team { roster: &'a Roster, certs: &'a AccountCerts },
    Account { trust: &'a Trust, certs: &'a [Cert], revocations: &'a [Revocation] },
}

impl Owners<'_> {
    /// Which project owner this describes.
    pub fn owner(&self) -> Owner {
        match self {
            Owners::Team { roster, .. } => Owner::Team(roster.team.clone()),
            Owners::Account { trust, .. } => Owner::Account(trust.account.clone()),
        }
    }

    /// `account`'s place in the project: its team role, or owner of its
    /// own account's project. `None` when it isn't in the project.
    pub fn role_of(&self, account: &str) -> Option<TeamRole> {
        match self {
            Owners::Team { roster, .. } => roster.member(account).map(|m| m.role),
            Owners::Account { trust, .. } => (trust.account == account).then_some(TeamRole::Owner),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DeviceKeys;

    /// `owner`'s project's delegation to `key`, named as `by`'s (no device's
    /// signature is read now).
    fn delegation(owner: &str, key: &HostedKey, by: &DeviceKeys, at: u64) -> Delegation {
        Delegation {
            project: "prj_1".into(),
            owner: owner.into(),
            key: key.public(),
            at,
            by: by.id(),
            sig: String::new(),
        }
    }

    /// An owner's revoke of `d` at `at`, as `by`'s device signed one before
    /// device keys went.
    pub(super) fn revoke(d: &Delegation, at: u64, by: &DeviceKeys) -> DelegationRevoke {
        let mut r =
            DelegationRevoke { project: d.project.clone(), delegation: d.id(), at, by: by.id(), sig: String::new() };
        r.sig = hex::encode(by.signature(r.body().as_bytes()));
        r
    }

    /// Only the key the delegation names says it ended, of that delegation,
    /// for that time. Nobody else's word counts, a former owner's included.
    #[test]
    fn only_the_delegated_key_closes_it() {
        let (key, owner, outsider) = (HostedKey::generate(), DeviceKeys::generate(), DeviceKeys::generate());
        let d = delegation("team:t1", &key, &owner, 10);
        let other = delegation("team:t1", &key, &owner, 11);
        let good = key.close(&d, 30);
        let mut moved = good.clone();
        moved.at = 50;
        let mut elsewhere = good.clone();
        elsewhere.project = "prj_2".into();
        // A device of an owner's, or of anyone's, signing in control's place.
        let signed_by = |by: &DeviceKeys| {
            let mut x = key.close(&d, 30);
            x.sig = hex::encode(by.signature(x.body().as_bytes()));
            x
        };
        for no in [
            HostedKey::generate().close(&d, 30),
            key.close(&other, 30),
            moved,
            elsewhere,
            signed_by(&owner),
            signed_by(&outsider),
        ] {
            assert!(!no.closes(&d), "{no:?}");
        }
        assert!(good.closes(&d));
    }

    /// Each entry of a list reads on its own.
    #[test]
    fn one_bad_entry_takes_nothing_else_with_it() {
        let (key, owner) = (HostedKey::generate(), DeviceKeys::generate());
        let d = delegation("team:t1", &key, &owner, 10);
        let (word, r) = (key.close(&d, 30), revoke(&d, 30, &owner));
        let (revokes, closed) = ends_listed(&serde_json::json!({
            "revocations": [{}, r, null, 7], "closed": [word, {}, "x"],
        }));
        assert_eq!((revokes, closed), (vec![r], vec![word]));
        assert_eq!(ends_listed(&serde_json::json!({ "revocations": {}, "closed": "x" })), (vec![], vec![]));
    }

    /// A time is a value, however it's written, up to 2^53 - 1.
    #[test]
    fn a_time_is_a_value_up_to_the_browsers_limit() {
        for (text, want) in [
            ("2500", Some(2500)),
            ("2500.0", Some(2500)),
            ("2.5e3", Some(2500)),
            ("0", Some(0)),
            ("-0.0", Some(0)),
            ("9007199254740991", Some(MAX_TIME)),
            ("9007199254740992", None),
            ("9007199254740992.0", None),
            ("18446744073709551615", None),
            ("2500.5", None),
            ("-1", None),
            ("-1.0", None),
            ("1e300", None),
            ("\"2500\"", None),
            ("true", None),
            ("null", None),
        ] {
            assert_eq!(read_time(&serde_json::from_str(text).unwrap()), want, "{text}");
        }
        let key = HostedKey::generate();
        let d = delegation("team:t1", &key, &DeviceKeys::generate(), 10);
        let word = key.close(&d, 30);
        let spelled = format!(
            r#"{{"closed":[{{"project":"{}","delegation":"{}","at":3e1,"sig":"{}"}}]}}"#,
            word.project, word.delegation, word.sig
        );
        let (_, closed) = ends_listed(&serde_json::from_str(&spelled).unwrap());
        assert_eq!(closed, std::slice::from_ref(&word));
        assert!(closed[0].closes(&d));
        assert!(!key.close(&d, MAX_TIME + 1).closes(&d));
    }

    /// Hex reads in either case on these papers, as everywhere in Rust. What's
    /// signed is the text as given.
    #[test]
    fn hex_reads_in_either_case() {
        let key = HostedKey::generate();
        let d = delegation("team:t1", &key, &DeviceKeys::generate(), 10);
        let mut upper = key.close(&d, 30);
        upper.sig = upper.sig.to_uppercase();
        assert!(upper.closes(&d));
        let mut named = d.clone();
        named.key = named.key.to_uppercase();
        assert!(named.well_formed());
    }

    /// A machine's certificate is its own domain: its signature is no
    /// device certificate's.
    #[test]
    fn a_machines_certificate_is_its_own_domain() {
        let key = HostedKey::generate();
        let d = delegation("team:t1", &key, &DeviceKeys::generate(), 10);
        let mk = DeviceKeys::generate();
        let mut c =
            HostedCert::new(&d, "hw_1", "box", &hex::encode(mk.noise_public), &hex::encode(mk.sign_public()), 20);
        key.sign(&mut c);
        assert!(c.check_form().is_ok() && verify_hex(&key.public(), c.body().as_bytes(), &c.sig));
        let as_daemon = Cert::new(&mk, "acct", crate::Kind::Daemon, "box");
        assert!(!verify_hex(&key.public(), as_daemon.body().as_bytes(), &c.sig));
        assert!(c.body().starts_with("arugula hosted machine v1\n"));
    }
}

#[cfg(test)]
mod fixed {
    use super::*;
    use crate::{DeviceKeys, Kind};

    /// Fixed keys, so the page's copy (`web/scripts/hosted.test.mjs`)
    /// checks the same bytes: an owner's root device, control's hosted
    /// key, and a box.
    pub(super) fn keys(sign: u8, noise: u8) -> DeviceKeys {
        DeviceKeys { noise_private: [0; 32], noise_public: [noise; 32], sign: SigningKey::from_bytes(&[sign; 32]) }
    }

    /// The page checks the same fixture (`web/scripts/hosted.fixture.json`):
    /// the same bodies, ids and signatures, from the same keys. The
    /// delegations and the revoke are signed as an owner's device signed
    /// them before device keys went.
    #[test]
    fn the_pages_fixture_is_these_bytes() {
        let owner = keys(2, 3);
        let mut root = Cert::new(&owner, "acct1", Kind::Browser, "laptop");
        root.created = 1000;
        root.sign_with(&owner);
        let key = HostedKey::from_seed(&[1; 32]);
        let signed = |mut d: Delegation| {
            d.by = owner.id();
            d.sig = hex::encode(owner.signature(d.body().as_bytes()));
            d
        };
        let d = signed(Delegation {
            project: "prj_1".into(),
            owner: "account:acct1".into(),
            key: key.public(),
            at: 2000,
            by: String::new(),
            sig: String::new(),
        });
        let boxk = keys(4, 5);
        let mut c =
            HostedCert::new(&d, "hw_1", "box", &hex::encode(boxk.noise_public), &hex::encode(boxk.sign_public()), 3000);
        key.sign(&mut c);
        let r = super::tests::revoke(&d, 4000, &owner);
        // Control's word that it ended, after the box was made and before.
        let (closed, closed_early) = (key.close(&d, 4000), key.close(&d, 2500));
        // The same owner's team's project.
        let td = signed(Delegation { owner: "team:t1".into(), ..d.clone() });
        let mut tc = HostedCert::new(
            &td,
            "hw_2",
            "box",
            &hex::encode(boxk.noise_public),
            &hex::encode(boxk.sign_public()),
            3000,
        );
        key.sign(&mut tc);
        let got = serde_json::json!({
            "root": root, "delegation": d, "id": d.id(), "cert": c, "revoke": r,
            "closed": closed, "closedEarly": closed_early,
            "team": { "delegation": td, "cert": tc },
        });
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/scripts/hosted.fixture.json");
        if std::env::var_os("ARUGULA_WRITE_FIXTURE").is_some() {
            std::fs::write(&path, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
        }
        let want: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(got, want, "ARUGULA_WRITE_FIXTURE=1 writes it again, if the formats changed on purpose");
        assert!(closed.closes(&d) && closed_early.closes(&d));
    }
}
