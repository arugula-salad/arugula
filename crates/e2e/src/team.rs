//! Teams (M19): who is in one and as what. Since aru-141 (Arugula #1005)
//! that's control's word: an owner writes a version on control's page, and
//! a team's machines and pages take it as control says
//! ([`Roster::on_controls_word`]). The papers here were signed by owners'
//! devices before device keys went (#1007); they're kept as control stores
//! them, with the bytes they were signed over, and nothing checks a
//! device's signature on them now (#2334).
//!
//! A roster lists each member's account, the root device that account was
//! known by when added ([`NO_ROOT`] for none), and their role:
//!
//! ```text
//! illogical team v1
//! team <id>
//! name <text>
//! version <n>
//! at <ms>
//! member <account> <root device> <owner|editor|viewer> <name>
//! by <device id>
//! ```
//!
//! A presigned invite lets the invitee write the next version themselves:
//! an [`Invite`] names a one-time key whose private half lives only in the
//! invite link, and the invitee's roster (`v: 2`) adds them, carries that
//! key's signature over who they are, and marks the invite spent; the
//! one-time key signs that version too.
//!
//! **Owner changes take a passkey** (DK7, #388, aru-126). A version that
//! changes who the owners are ([`Roster::changes_owners`]) needs a
//! user-verified passkey assertion over its bytes ([`Roster::owner_challenge`])
//! from an owner of the version before ([`OwnerProof`]). The hub asks for it
//! and keeps it beside the version, where anyone can check it against the
//! account's published passkey log. Editors are made with no passkey.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{Cert, DeviceKeys, Revocation, cert::verify_hex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum TeamRole {
    Owner,
    Editor,
    Viewer,
}

impl TeamRole {
    pub fn as_str(self) -> &'static str {
        match self {
            TeamRole::Owner => "owner",
            TeamRole::Editor => "editor",
            TeamRole::Viewer => "viewer",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Member {
    pub account: String,
    /// The account's root device, as the owner who added them saw it.
    pub root: String,
    pub role: TeamRole,
    /// To show (a login); no spaces or control characters.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Roster {
    pub v: u32,
    pub team: String,
    pub name: String,
    pub version: u64,
    pub at: u64,
    pub members: Vec<Member>,
    /// Invites already redeemed (v2), so each works once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spent: Vec<Spent>,
    /// The presigned invite this version redeems (v2), when an invitee
    /// rather than an owner signs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redeem: Option<Redeem>,
    /// The signing device.
    pub by: String,
    pub sig: String,
}

/// An invite an owner's device signed ahead of time: whoever holds the
/// private half of `key` may add themselves, once, as `role`, until
/// `expires`.
///
/// ```text
/// illogical team invite v1
/// team <id>
/// role <editor|viewer>
/// expires <ms>
/// key <ed25519 public key, hex>
/// by <device id>
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Invite {
    pub team: String,
    pub role: TeamRole,
    pub expires: u64,
    /// The one-time key; it also names the invite.
    pub key: String,
    /// The owner's signing device.
    pub by: String,
    pub sig: String,
}

impl Invite {
    pub fn body(&self) -> String {
        // Frozen (#504): this and every signed body below; see `frozen.rs`.
        format!(
            "illogical team invite v1\nteam {}\nrole {}\nexpires {}\nkey {}\nby {}\n",
            self.team,
            self.role.as_str(),
            self.expires,
            self.key,
            self.by
        )
    }

    pub fn sign_with(&mut self, keys: &DeviceKeys) {
        self.by = keys.id();
        self.sig = hex::encode(keys.signature(self.body().as_bytes()));
    }

    /// What the one-time key signs: this member, at this version, so the
    /// proof can't be moved to another account or replayed later.
    ///
    /// ```text
    /// illogical team redeem v1
    /// team <id>
    /// version <n>
    /// member <account> <root device> <role> <name>
    /// key <one-time key>
    /// ```
    pub fn redeem_body(&self, version: u64, m: &Member) -> String {
        format!(
            "illogical team redeem v1\nteam {}\nversion {version}\nmember {} {} {} {}\nkey {}\n",
            self.team,
            m.account,
            m.root,
            m.role.as_str(),
            m.name,
            self.key
        )
    }
}

/// An *Ask me first* invite (#762): an owner's device signs it with a
/// one-time key whose private half lives only in the link, as a presigned
/// [`Invite`] does. Whoever uses the link proves they held it by signing
/// [`AskInvite::ask_body`] (their account and root) with that key, and an
/// owner then admits them by signing the next roster (a plain v1, so older
/// daemons follow it). Control never holds the key, so it can't put a
/// request of its own in front of an owner. Its own domain, so an owner
/// can't be made to have presigned one.
///
/// ```text
/// arugula team ask invite v1
/// team <id>
/// role <owner|editor|viewer>
/// made <ms>
/// expires <ms>
/// key <ed25519 public key, hex>
/// by <device id>
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AskInvite {
    pub team: String,
    pub role: TeamRole,
    /// When the owner made the link, as their device's clock said.
    pub made: u64,
    pub expires: u64,
    /// The one-time key; it also names the invite.
    pub key: String,
    /// The owner's signing device.
    pub by: String,
    pub sig: String,
}

impl AskInvite {
    pub fn body(&self) -> String {
        format!(
            "arugula team ask invite v1\nteam {}\nrole {}\nmade {}\nexpires {}\nkey {}\nby {}\n",
            self.team,
            self.role.as_str(),
            self.made,
            self.expires,
            self.key,
            self.by
        )
    }

    pub fn sign_with(&mut self, keys: &DeviceKeys) {
        self.by = keys.id();
        self.sig = hex::encode(keys.signature(self.body().as_bytes()));
    }

    /// What the one-time key signs for whoever used the link: their
    /// account and its root device, so the proof can't be moved to
    /// another account.
    ///
    /// ```text
    /// arugula team ask v1
    /// team <id>
    /// account <account>
    /// root <root device>
    /// key <one-time key>
    /// ```
    pub fn ask_body(&self, account: &str, root: &str) -> String {
        format!("arugula team ask v1\nteam {}\naccount {account}\nroot {root}\nkey {}\n", self.team, self.key)
    }

    /// Whether `proof` is the one-time key's signature for `account` and
    /// `root`.
    pub fn proves(&self, account: &str, root: &str, proof: &str) -> bool {
        verify_hex(&self.key, self.ask_body(account, root).as_bytes(), proof)
    }
}

/// An invite that's been used, kept until it would have expired anyway.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Spent {
    pub key: String,
    pub expires: u64,
}

/// A roster version written by an invitee: the invite, and the one-time
/// key's signature over [`Invite::redeem_body`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Redeem {
    pub invite: Invite,
    pub proof: String,
}

/// What a team daemon pins when it joins: the team and its founder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TeamPin {
    pub team: String,
    pub founder: String,
    pub founder_root: String,
}

/// A joined machine moved into a team, between teams, or back to its
/// account, after it joined: a device of its own account signed it once;
/// since aru-141 (Arugula #1004) it's control's word
/// ([`Move::on_controls_word`]), and the daemon applies only a move newer
/// than the last it took.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Move {
    /// The team it's in from now on; none for its own account.
    #[serde(default)]
    pub team: Option<TeamPin>,
    /// When it was made (ms); a daemon takes only newer ones.
    pub at: u64,
    /// The signing device; empty on control's word.
    pub by: String,
    pub sig: String,
}

impl Move {
    /// Whether this move is control's word, not a device's (aru-141,
    /// Arugula #1004): it names no signer and carries no signature, as a
    /// person with no device key made it on control's page. The hub takes
    /// one only from the machine's own account, or a team owner taking it
    /// out of the team, signed in on its page; a daemon takes it as control
    /// says, as it takes a team's roster on control's word
    /// ([`Roster::on_controls_word`]).
    pub fn on_controls_word(&self) -> bool {
        self.by.is_empty() && self.sig.is_empty()
    }

    /// ```text
    /// illogical machine move v1
    /// daemon <device id>
    /// team <id>|-
    /// founder <account>|-
    /// founder_root <device id>|-
    /// at <ms>
    /// ```
    pub fn body(daemon: &str, team: Option<&TeamPin>, at: u64) -> String {
        let (t, f, r) = team.map_or(("-", "-", "-"), |p| (&p.team, &p.founder, &p.founder_root));
        format!("illogical machine move v1\ndaemon {daemon}\nteam {t}\nfounder {f}\nfounder_root {r}\nat {at}\n")
    }
}

/// Whether a team is locked (only its owners get in while it is), as an
/// owner's device signed it once. Control keeps the latest and hands it
/// out, and a machine takes control's word for it (Arugula #3645).
///
/// ```text
/// arugula team lock v1
/// team <id>
/// locked yes|no
/// version <the roster version it was signed against>
/// at <ms>
/// by <device id>
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TeamLock {
    pub team: String,
    pub locked: bool,
    pub version: u64,
    pub at: u64,
    pub by: String,
    pub sig: String,
}

impl TeamLock {
    pub fn body(&self) -> String {
        format!(
            "arugula team lock v1\nteam {}\nlocked {}\nversion {}\nat {}\nby {}\n",
            self.team,
            if self.locked { "yes" } else { "no" },
            self.version,
            self.at,
            self.by
        )
    }

    pub fn sign_with(&mut self, keys: &DeviceKeys) {
        self.by = keys.id();
        self.sig = hex::encode(keys.signature(self.body().as_bytes()));
    }
}

/// What a roster names as the root of an account with none (aru-141): a
/// person who signed up after device keys stopped being made. No device
/// chains to it, so it lets no device in anywhere.
pub const NO_ROOT: &str = "-";

/// Every member account's certificates and revocations, as control hands
/// them out.
pub type AccountCerts = HashMap<String, (Vec<Cert>, Vec<Revocation>)>;

fn word(s: &str) -> bool {
    !s.is_empty() && s.len() <= 120 && !s.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// A passkey's word that a person meant a roster version's owner change
/// (DK7, #388, aru-126): one user-verified WebAuthn assertion whose
/// challenge is SHA-256 of the version's bytes ([`Roster::owner_challenge`]),
/// from a passkey of `account`, an owner of the version before. The hub
/// keeps it beside the version with when it took it (`at`, the hub's
/// clock: when [`OwnerProof::checks`] asks the passkey to have been live)
/// and hands it out with the rosters, so anyone can check it against the
/// account's published passkey log ([`crate::passkey`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OwnerProof {
    /// The owner (of the version before) whose passkey it is.
    pub account: String,
    /// Its assertion; `passkey.id` is the credential.
    pub passkey: crate::passkey::Assertion,
    /// When the hub took it (ms).
    pub at: u64,
}

/// Why an [`OwnerProof`] doesn't check out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerProofRefusal {
    /// Its account wasn't an owner of the version before.
    NotAnOwner,
    /// The account's passkey log doesn't bear it out.
    Passkey(crate::passkey::Refusal),
}

impl OwnerProofRefusal {
    /// In words, for a person.
    pub fn says(self) -> String {
        match self {
            OwnerProofRefusal::NotAnOwner => "only one of the team's owners changes who its owners are".into(),
            OwnerProofRefusal::Passkey(r) => format!("the passkey doesn't check out: {r}"),
        }
    }
}

impl OwnerProof {
    /// Whether it's the passkey of `account`, an owner in `prev`, over
    /// exactly `roster`'s bytes, live in `account`'s passkey `log` at its
    /// `at`, from an origin `origins` allows for that passkey's RP
    /// (control's sites), with the person verified
    /// (`crate::passkey::verify`).
    pub fn checks<'a>(
        &self,
        roster: &Roster,
        prev: &Roster,
        log: &'a crate::passkey::Log,
        origins: &crate::passkey::Origins,
    ) -> Result<crate::passkey::Verified<'a>, OwnerProofRefusal> {
        if prev.member(&self.account).is_none_or(|m| m.role != TeamRole::Owner) {
            return Err(OwnerProofRefusal::NotAnOwner);
        }
        crate::passkey::verify(log, &self.account, &self.passkey, &roster.owner_challenge(), self.at, origins)
            .map_err(OwnerProofRefusal::Passkey)
    }
}

impl Roster {
    pub fn body(&self) -> String {
        let mut b = format!(
            "illogical team v{}\nteam {}\nname {}\nversion {}\nat {}\n",
            self.v, self.team, self.name, self.version, self.at
        );
        for m in &self.members {
            b.push_str(&format!("member {} {} {} {}\n", m.account, m.root, m.role.as_str(), m.name));
        }
        // v1 bodies stay as they were, so older daemons check them.
        for s in &self.spent {
            b.push_str(&format!("spent {} {}\n", s.key, s.expires));
        }
        if let Some(r) = &self.redeem {
            b.push_str(&format!("redeem {} {}\n", r.invite.key, r.proof));
        }
        b.push_str(&format!("by {}\n", self.by));
        b
    }

    pub fn well_formed(&self) -> bool {
        let shape = match self.v {
            1 => self.spent.is_empty() && self.redeem.is_none(),
            2 => self.spent.iter().all(|s| word(&s.key)),
            _ => false,
        };
        shape
            && word(&self.team)
            && !self.name.is_empty()
            && self.name.len() <= 80
            && !self.name.chars().any(char::is_control)
            && self.members.iter().all(|m| word(&m.account) && word(&m.root) && word(&m.name))
            && self.members.iter().any(|m| m.role == TeamRole::Owner)
    }

    pub fn sign_with(&mut self, keys: &DeviceKeys) {
        self.by = keys.id();
        self.sig = hex::encode(keys.signature(self.body().as_bytes()));
    }

    /// Sign a version that redeems a presigned invite, with the invite's
    /// one-time key `k`.
    pub fn sign_redeem(&mut self, k: &DeviceKeys) {
        self.by = hex::encode(k.sign_public());
        self.sig = hex::encode(k.signature(self.body().as_bytes()));
    }

    /// Whether this version is control's word, not an owner's device's
    /// (aru-141, Arugula #1005): it names no signer and carries no
    /// signature (an owner with no device key wrote it on control's page),
    /// or it redeems a one-click invite no device signed (control made it
    /// for such an owner; the link's one-time key still signs the version).
    /// The hub takes one only from an owner signed in on its page, and a
    /// team's machines and pages take it as control says: the team's
    /// members and roles are control's.
    pub fn on_controls_word(&self) -> bool {
        (self.by.is_empty() && self.sig.is_empty())
            || self.redeem.as_ref().is_some_and(|r| r.invite.by.is_empty() && r.invite.sig.is_empty())
    }

    pub fn member(&self, account: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.account == account)
    }

    /// Whether this version changes who the team's owners are since
    /// `prev`: someone made an owner or no longer one (removed, or now an
    /// editor or a viewer), or an owner's entry moved to another root
    /// (another identity for that account). The hub takes one only with an
    /// [`OwnerProof`] (DK7). A first version has nothing before it: its
    /// founder is its owner.
    pub fn changes_owners(&self, prev: &Roster) -> bool {
        fn owners(r: &Roster) -> Vec<(&str, &str)> {
            let mut o: Vec<(&str, &str)> = r
                .members
                .iter()
                .filter(|m| m.role == TeamRole::Owner)
                .map(|m| (m.account.as_str(), m.root.as_str()))
                .collect();
            o.sort_unstable();
            o
        }
        owners(self) != owners(prev)
    }

    /// The WebAuthn challenge an [`OwnerProof`]'s passkey signs: SHA-256 of
    /// [`Roster::body`] (which names the signing device, so the device
    /// signs first), base64url without padding, as a deploy approval's is.
    pub fn owner_challenge(&self) -> String {
        use base64::Engine as _;
        use sha2::{Digest as _, Sha256};
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(self.body().as_bytes()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;

    struct Person {
        account: String,
        keys: DeviceKeys,
        cert: Cert,
    }

    fn person(account: &str) -> Person {
        let keys = DeviceKeys::generate();
        let mut cert = Cert::new(&keys, account, Kind::Browser, "laptop");
        cert.sign_with(&keys);
        Person { account: account.into(), keys, cert }
    }

    fn member(p: &Person, role: TeamRole) -> Member {
        Member { account: p.account.clone(), root: p.cert.device.clone(), role, name: format!("{}-login", p.account) }
    }

    fn roster(version: u64, members: Vec<Member>, by: &Person) -> Roster {
        let mut r = Roster {
            v: 1,
            team: "t1".into(),
            name: "Acme".into(),
            version,
            at: 1,
            members,
            spent: vec![],
            redeem: None,
            by: String::new(),
            sig: String::new(),
        };
        r.sign_with(&by.keys);
        r
    }

    /// DK7: who the owners are changes when someone becomes an owner, stops
    /// being one (removed or made an editor) or an owner's root moves;
    /// editors and viewers coming and going, and a rename, don't.
    #[test]
    fn an_owner_change_is_a_change_of_who_the_owners_are() {
        let (alice, bob, carol) = (person("alice"), person("bob"), person("carol"));
        let v1 = roster(1, vec![member(&alice, TeamRole::Owner), member(&bob, TeamRole::Editor)], &alice);
        let next = |members: Vec<Member>| roster(2, members, &alice);
        let alice_m = member(&alice, TeamRole::Owner);
        for (what, members, changes) in [
            ("bob made an owner", vec![alice_m.clone(), member(&bob, TeamRole::Owner)], true),
            ("bob made a viewer", vec![alice_m.clone(), member(&bob, TeamRole::Viewer)], false),
            ("bob removed", vec![alice_m.clone()], false),
            (
                "carol in as an editor",
                vec![alice_m.clone(), member(&bob, TeamRole::Editor), member(&carol, TeamRole::Editor)],
                false,
            ),
            (
                "carol in as an owner",
                vec![alice_m.clone(), member(&bob, TeamRole::Editor), member(&carol, TeamRole::Owner)],
                true,
            ),
            ("alice an editor", vec![member(&alice, TeamRole::Editor), member(&bob, TeamRole::Owner)], true),
            (
                "alice's root moved",
                vec![Member { root: carol.cert.device.clone(), ..alice_m.clone() }, member(&bob, TeamRole::Editor)],
                true,
            ),
            // The same owners in another order.
            ("reordered", vec![member(&bob, TeamRole::Editor), alice_m.clone()], false),
        ] {
            assert_eq!(next(members).changes_owners(&v1), changes, "{what}");
        }
        let mut renamed = v1.clone();
        renamed.name = "Other".into();
        assert!(!renamed.changes_owners(&v1));
        // Removing one of two owners.
        let two = roster(2, vec![alice_m.clone(), member(&bob, TeamRole::Owner)], &alice);
        assert!(roster(3, vec![alice_m], &alice).changes_owners(&two));
    }

    /// DK7: an owner change's passkey proof is an owner's (of the version
    /// before), over exactly that version's bytes, from a passkey live in
    /// that owner's log, user verified, from control's site.
    #[test]
    fn an_owner_proof_is_an_owners_passkey_over_the_version() {
        use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};
        use ed25519_dalek::Signer as _;
        use sha2::{Digest as _, Sha256};

        use crate::passkey::{self, Assertion, Change, Draft, Log, Refusal};

        let (alice, bob) = (person("alice"), person("bob"));
        let key = |n: u8| ed25519_dalek::SigningKey::from_bytes(&[n; 32]);
        let log_of = |account: &str, n: u8| {
            let d = Draft {
                account: account.into(),
                event: Change::Added,
                credential: format!("pk-{account}"),
                rp: "control.test".into(),
                alg: passkey::EDDSA,
                key: key(n).verifying_key().to_bytes().to_vec(),
                aaguid: passkey::NO_AAGUID.into(),
                at: 10,
                by: "signup".into(),
            };
            Log { account: account.into(), events: vec![d.after(None)], began: None }
        };
        let assert = |account: &str, n: u8, challenge: &str, flags: u8, origin: &str| {
            let cd = serde_json::to_vec(
                &serde_json::json!({ "type": "webauthn.get", "challenge": challenge, "origin": origin }),
            )
            .unwrap();
            let mut data = Sha256::digest(b"control.test").to_vec();
            data.push(flags);
            data.extend_from_slice(&0u32.to_be_bytes());
            let mut msg = data.clone();
            msg.extend_from_slice(&Sha256::digest(&cd));
            Assertion {
                id: format!("pk-{account}"),
                client_data_json: B64.encode(&cd),
                authenticator_data: B64.encode(&data),
                signature: B64.encode(key(n).sign(&msg).to_bytes()),
            }
        };
        let origins = passkey::origins_of_sites(["https://control.test"]);
        let v1 = roster(1, vec![member(&alice, TeamRole::Owner), member(&bob, TeamRole::Editor)], &alice);
        let v2 = roster(2, vec![member(&alice, TeamRole::Owner), member(&bob, TeamRole::Owner)], &alice);
        let (alice_log, bob_log) = (log_of("alice", 1), log_of("bob", 2));
        let proof = |account: &str, n: u8, challenge: &str, flags: u8, origin: &str| OwnerProof {
            account: account.into(),
            passkey: assert(account, n, challenge, flags, origin),
            at: 100,
        };
        let good = proof("alice", 1, &v2.owner_challenge(), passkey::UP | passkey::UV, "https://control.test");
        assert!(good.checks(&v2, &v1, &alice_log, &origins).is_ok());
        // Bob, an editor before it, can't make himself an owner.
        let bobs = proof("bob", 2, &v2.owner_challenge(), passkey::UP | passkey::UV, "https://control.test");
        assert_eq!(bobs.checks(&v2, &v1, &bob_log, &origins).err(), Some(OwnerProofRefusal::NotAnOwner));
        // Over another version's bytes.
        let mut other = v2.clone();
        other.members[1].account = "mallory".into();
        assert_eq!(
            good.checks(&other, &v1, &alice_log, &origins).err(),
            Some(OwnerProofRefusal::Passkey(Refusal::Challenge))
        );
        // Another account's passkey, or a passkey not in alice's log.
        let as_bob = OwnerProof { account: "alice".into(), ..bobs.clone() };
        assert_eq!(
            as_bob.checks(&v2, &v1, &alice_log, &origins).err(),
            Some(OwnerProofRefusal::Passkey(Refusal::NotLive))
        );
        assert_eq!(good.checks(&v2, &v1, &bob_log, &origins).err(), Some(OwnerProofRefusal::Passkey(Refusal::Account)));
        // Not user-verified, or from another site.
        let unverified = proof("alice", 1, &v2.owner_challenge(), passkey::UP, "https://control.test");
        assert_eq!(
            unverified.checks(&v2, &v1, &alice_log, &origins).err(),
            Some(OwnerProofRefusal::Passkey(Refusal::User))
        );
        let elsewhere = proof("alice", 1, &v2.owner_challenge(), passkey::UP | passkey::UV, "https://evil.test");
        assert_eq!(
            elsewhere.checks(&v2, &v1, &alice_log, &origins).err(),
            Some(OwnerProofRefusal::Passkey(Refusal::Origin))
        );
        // Before the passkey was added.
        let early = OwnerProof { at: 5, ..good.clone() };
        assert_eq!(
            early.checks(&v2, &v1, &alice_log, &origins).err(),
            Some(OwnerProofRefusal::Passkey(Refusal::NotLive))
        );
        // The proof is over the bytes, which name the signing device: one
        // over another device's signing of the same members doesn't count.
        let mut by_other = v2.clone();
        by_other.sign_with(&DeviceKeys::generate());
        assert_ne!(by_other.owner_challenge(), v2.owner_challenge(), "the signing device is in the bytes");
        assert_eq!(
            good.checks(&by_other, &v1, &alice_log, &origins).err(),
            Some(OwnerProofRefusal::Passkey(Refusal::Challenge))
        );
    }

    #[test]
    fn an_ask_invites_proof_names_its_holder() {
        let (alice, bob, mallory) = (person("alice"), person("bob"), person("mallory"));
        let k = DeviceKeys::generate();
        let mut inv = AskInvite {
            team: "t1".into(),
            role: TeamRole::Owner,
            made: 1,
            expires: 2,
            key: hex::encode(k.sign_public()),
            by: String::new(),
            sig: String::new(),
        };
        inv.sign_with(&alice.keys);
        let proof = hex::encode(k.signature(inv.ask_body("bob", &bob.cert.device).as_bytes()));
        assert!(inv.proves("bob", &bob.cert.device, &proof));
        // Control can't move Bob's proof to an account (or a root) of its own.
        assert!(!inv.proves("mallory", &mallory.cert.device, &proof));
        assert!(!inv.proves("bob", &mallory.cert.device, &proof));
        // Nor sign one without the link's key.
        let forged = hex::encode(mallory.keys.signature(inv.ask_body("mallory", &mallory.cert.device).as_bytes()));
        assert!(!inv.proves("mallory", &mallory.cert.device, &forged));
        // Its owner's signature never reads as a presigned invite's.
        let as_presigned = Invite {
            team: inv.team.clone(),
            role: TeamRole::Editor,
            expires: inv.expires,
            key: inv.key.clone(),
            by: inv.by.clone(),
            sig: inv.sig.clone(),
        };
        assert!(!verify_hex(&alice.cert.sign, as_presigned.body().as_bytes(), &as_presigned.sig));
    }

    /// aru-141 (#1004): only a move with neither signer nor signature is
    /// control's word; a signed one isn't.
    #[test]
    fn a_move_on_controls_word_names_no_signer() {
        let alice = person("alice");
        let pin = TeamPin { team: "t1".into(), founder: "alice".into(), founder_root: alice.cert.device.clone() };
        let into = Move {
            team: Some(pin.clone()),
            at: 5,
            by: alice.cert.device.clone(),
            sig: hex::encode(alice.keys.signature(Move::body("box", Some(&pin), 5).as_bytes())),
        };
        assert!(!into.on_controls_word());
        assert!(Move { by: String::new(), sig: String::new(), ..into.clone() }.on_controls_word());
        assert!(!Move { sig: String::new(), ..into.clone() }.on_controls_word());
    }
}
