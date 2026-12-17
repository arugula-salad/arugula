//! Device certificates and revocations, as data: what control stored and
//! still hands out, and the bytes they were signed over. Device keys are
//! gone (#1007): nothing checks a chain of certificates back to an
//! account's root any more, so the code that did went too (#2334). A
//! machine's own certificate still carries its keys (its join code is
//! derived from them), and its join is answered with a MAC ([`join_mac`],
//! [`one_click_mac`]).
//!
//! What was signed is a fixed line format, so browsers (WebCrypto Ed25519)
//! and Rust produce the same bytes without agreeing on JSON:
//!
//! ```text
//! illogical device v1
//! account <id>
//! device <id>
//! kind browser|cli|daemon|recovery|app
//! name <text: no control characters, at most 64 chars>
//! noise <hex>
//! sign <hex>
//! created <ms>
//! approver <device id>
//! ```

use std::collections::HashMap;

use anyhow::{bail, ensure};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::keys::{DeviceKeys, device_id, hex32};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Browser,
    Cli,
    Daemon,
    /// A recovery code: approved a new device when every other was lost.
    Recovery,
    /// The desktop app's window. Older readers don't know this word:
    /// control left `app` certificates out of what it answered a client
    /// that didn't say it knew them (`app-devices`).
    App,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Browser => "browser",
            Kind::Cli => "cli",
            Kind::Daemon => "daemon",
            Kind::Recovery => "recovery",
            Kind::App => "app",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Cert {
    pub v: u32,
    pub account: String,
    pub device: String,
    pub kind: Kind,
    pub name: String,
    /// X25519 public key, hex (zeros for a recovery code).
    pub noise: String,
    /// Ed25519 public key, hex.
    pub sign: String,
    pub created: u64,
    /// The device that signed this; the device itself for the root.
    pub approver: String,
    /// Ed25519 signature by the approver over [`Cert::body`], hex; empty
    /// until approved.
    #[serde(default)]
    pub sig: String,
}

fn plain(s: &str, max: usize) -> bool {
    !s.is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

fn token(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl Cert {
    /// An unsigned certificate for `keys`.
    pub fn new(keys: &DeviceKeys, account: &str, kind: Kind, name: &str) -> Self {
        Self {
            v: 1,
            account: account.to_owned(),
            device: keys.id(),
            kind,
            name: name.to_owned(),
            noise: hex::encode(keys.noise_public),
            sign: hex::encode(keys.sign_public()),
            created: crate::now_ms(),
            approver: String::new(),
            sig: String::new(),
        }
    }

    pub fn body(&self) -> String {
        // Frozen (#504): signed into every certificate; see `frozen.rs`.
        format!(
            "illogical device v1\naccount {}\ndevice {}\nkind {}\nname {}\nnoise {}\nsign {}\ncreated {}\napprover {}\n",
            self.account,
            self.device,
            self.kind.as_str(),
            self.name,
            self.noise,
            self.sign,
            self.created,
            self.approver
        )
    }

    /// Well formed, with an id that matches its keys. Says nothing about
    /// the signature.
    pub fn check_form(&self) -> anyhow::Result<()> {
        ensure!(self.v == 1, "unknown certificate version {}", self.v);
        ensure!(token(&self.account), "bad account id");
        ensure!(token(&self.approver), "no approver");
        ensure!(plain(&self.name, 64), "a device name is 1 to 64 characters, none of them control characters");
        let (noise, sign) = (hex32(&self.noise)?, hex32(&self.sign)?);
        ensure!(device_id(&noise, &sign) == self.device, "device id doesn't match its keys");
        Ok(())
    }

    /// A request to be approved: well formed apart from the account and
    /// approver, which the approver fills in.
    pub fn check_request(&self) -> anyhow::Result<()> {
        ensure!(self.v == 1, "unknown certificate version {}", self.v);
        ensure!(plain(&self.name, 64), "a device name is 1 to 64 characters, none of them control characters");
        let (noise, sign) = (hex32(&self.noise)?, hex32(&self.sign)?);
        ensure!(device_id(&noise, &sign) == self.device, "device id doesn't match its keys");
        Ok(())
    }

    /// The same device, kind and name: what an approval may not change.
    pub fn same_request(&self, other: &Cert) -> bool {
        (&self.device, &self.noise, &self.sign, self.kind, &self.name)
            == (&other.device, &other.noise, &other.sign, other.kind, &other.name)
    }

    pub fn noise_key(&self) -> [u8; 32] {
        hex32(&self.noise).unwrap_or_default()
    }

    /// Sign as `approver` (setting `approver` first).
    pub fn sign_with(&mut self, approver: &DeviceKeys) {
        self.approver = approver.id();
        self.sig = hex::encode(approver.signature(self.body().as_bytes()));
    }
}

/// `sig_hex` is `sign_hex`'s Ed25519 signature of `msg`. The answer is
/// kept ([`Checked`]): the same key, bytes and signature again are
/// answered without checking again.
pub fn verify_hex(sign_hex: &str, msg: &[u8], sig_hex: &str) -> bool {
    let what = Checked::key(sign_hex, msg, sig_hex);
    if let Some(ok) = CHECKED.lock().unwrap_or_else(|e| e.into_inner()).get(&what) {
        return ok;
    }
    let ok = verify_now(sign_hex, msg, sig_hex);
    CHECKED.lock().unwrap_or_else(|e| e.into_inner()).put(what, ok);
    ok
}

/// [`verify_hex`], checked now: what [`Checked`] keeps.
fn verify_now(sign_hex: &str, msg: &[u8], sig_hex: &str) -> bool {
    let key = hex32(sign_hex).and_then(|k| Ok(VerifyingKey::from_bytes(&k)?));
    verify(&key, msg, sig_hex)
}

/// Signature checks made, and their answers, by exactly what was checked:
/// the signer's key and the signature as given (hex) and the signed bytes.
/// A check is a pure function of those three, so a kept answer is the one
/// checking again would give; anything that differs in a byte is another
/// entry. In memory only, never saved, and bounded: at most
/// [`Checked::KEPT`] answers, those looked at least recently going first
/// (#363).
struct Checked {
    /// Answers kept or looked at since `before` was set aside.
    now: HashMap<Vec<u8>, bool>,
    /// The ones before that: looked at again, an answer moves to `now`.
    before: HashMap<Vec<u8>, bool>,
}

static CHECKED: std::sync::LazyLock<std::sync::Mutex<Checked>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(Checked { now: HashMap::new(), before: HashMap::new() }));

impl Checked {
    const KEPT: usize = 4096;

    /// Key, signature and bytes, each after its length: no two different
    /// checks share one.
    fn key(sign_hex: &str, msg: &[u8], sig_hex: &str) -> Vec<u8> {
        let mut k = Vec::with_capacity(24 + sign_hex.len() + sig_hex.len() + msg.len());
        for part in [sign_hex.as_bytes(), sig_hex.as_bytes(), msg] {
            k.extend_from_slice(&(part.len() as u64).to_le_bytes());
            k.extend_from_slice(part);
        }
        k
    }

    fn get(&mut self, k: &[u8]) -> Option<bool> {
        if let Some(&ok) = self.now.get(k) {
            return Some(ok);
        }
        let ok = self.before.remove(k)?;
        self.put(k.to_vec(), ok);
        Some(ok)
    }

    fn put(&mut self, k: Vec<u8>, ok: bool) {
        if self.now.len() >= Self::KEPT / 2 {
            self.before = std::mem::take(&mut self.now);
        }
        self.now.insert(k, ok);
    }
}

fn verify(key: &anyhow::Result<VerifyingKey>, msg: &[u8], sig_hex: &str) -> bool {
    let Ok(key) = key else { return false };
    let Ok(sig) = hex::decode(sig_hex) else { return false };
    let Ok(sig) = <[u8; 64]>::try_from(sig.as_slice()) else { return false };
    key.verify_strict(msg, &Signature::from_bytes(&sig)).is_ok()
}

/// A device taken off the account, signed by one of its devices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Revocation {
    pub v: u32,
    pub account: String,
    pub device: String,
    pub at: u64,
    pub by: String,
    pub sig: String,
}

impl Revocation {
    pub fn new(account: &str, device: &str, by: &DeviceKeys) -> Self {
        let mut r = Self {
            v: 1,
            account: account.into(),
            device: device.into(),
            at: crate::now_ms(),
            by: by.id(),
            sig: String::new(),
        };
        r.sig = hex::encode(by.signature(r.body().as_bytes()));
        r
    }

    pub fn body(&self) -> String {
        format!(
            "illogical revoke v1\naccount {}\ndevice {}\nat {}\nby {}\n",
            self.account, self.device, self.at, self.by
        )
    }
}

/// What a daemon pinned when it joined: the account and its root device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Trust {
    pub account: String,
    pub root: String,
}

/// What a daemon signs with its own key when it asks to join (0.17 and
/// newer): that whoever asks holds the key, not just its certificate.
pub fn join_proof_body(cert: &Cert, ms: u64) -> String {
    format!("illogical join proof v1\n{ms}\n{}", cert.body())
}

/// The letters join codes and join secrets are written in: base32 without
/// I, L, O and U.
const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTVWXYZ0123456789";

/// The code a daemon shows when joining, derived from its keys: the device
/// approving it recomputes it from the certificate control shows, so
/// control can't swap in a key of its own. Ten base32 characters, as
/// `XXXXX-XXXXX`.
pub fn join_code(cert: &Cert) -> String {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(format!("illogical join\n{}\n{}\n", cert.noise, cert.sign).as_bytes());
    let mut bits: u64 = u64::from_be_bytes(h[..8].try_into().unwrap());
    let mut s = String::new();
    for i in 0..10 {
        if i == 5 {
            s.push('-');
        }
        s.push(ALPHABET[(bits >> 59) as usize] as char);
        bits <<= 5;
    }
    s
}

/// A signed request to control, as the `x-arugula-auth` header's value:
/// `v2 <device id> <ms> <nonce> <sig>`, signed over the method, the path
/// and query, the time, a fresh nonce and the body's SHA-256. Daemons sign
/// every request this way, and so does the CLI (M49).
pub fn request_auth(keys: &DeviceKeys, method: &str, path_and_query: &str, body: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let ms = crate::now_ms();
    let nonce = hex::encode(crate::random::<16>());
    let digest = hex::encode(Sha256::digest(body));
    let msg = format!("illogical daemon auth v2\n{method}\n{path_and_query}\n{ms}\n{nonce}\n{digest}\n");
    format!("v2 {} {ms} {nonce} {}", keys.id(), hex::encode(keys.signature(msg.as_bytes())))
}

/// Parse a code as typed: case, spaces and dashes don't matter.
pub fn normalize_code(s: &str) -> anyhow::Result<String> {
    let c: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect();
    if c.len() != 10 {
        bail!("a join code is ten letters and digits");
    }
    Ok(format!("{}-{}", &c[..5], &c[5..]))
}

// ---------------------------------------------------------------- the join secret (#760)
//
// A machine (or the CLI) joining makes a secret of its own and puts it in
// the approval link after the code: `#join=<code>.<secret>`. The fragment
// never reaches control's server, and the page sends control only the
// code. The approving device answers with a MAC under the secret over the
// account it approves into and the machine's keys ([`join_mac`]); the
// machine checks it and pins that root without asking anyone to compare
// fingerprints. Control sees the MAC but not the secret, so it can't make
// one for an account of its own, nor for a key of its own.
//
// Control does see a MAC, so it could try secrets offline against it: the
// secret is 16 characters (80 bits), not the code's 10, which puts that out
// of reach in the ten minutes a join lasts. A wrong MAC ends the join
// (the machine drops its key), so the online guess is one per code.

/// The feature a daemon (or the CLI) names when it asks to join with a
/// secret, so the page knows to send a MAC (`features=join-secret`).
pub const JOIN_SECRET: &str = "join-secret";

/// How many characters a join secret has (5 bits each).
const SECRET_LEN: usize = 16;

/// A new join secret, as `XXXX-XXXX-XXXX-XXXX`.
pub fn join_secret() -> String {
    let raw: String = crate::random::<SECRET_LEN>().iter().map(|b| ALPHABET[usize::from(b & 31)] as char).collect();
    group_secret(&raw)
}

fn group_secret(raw: &str) -> String {
    raw.as_bytes().chunks(4).map(|c| std::str::from_utf8(c).unwrap_or_default()).collect::<Vec<_>>().join("-")
}

/// What the approving device MACs under the secret: the account it
/// approves the machine into (its id and root device) and the machine's
/// keys. Domain-separated from every other use of these keys.
fn join_mac_body(trust: &Trust, cert: &Cert) -> String {
    format!(
        "arugula join secret v1\naccount {}\nroot {}\ndevice {}\nnoise {}\nsign {}\n",
        trust.account, trust.root, cert.device, cert.noise, cert.sign
    )
}

fn join_hmac(secret: &str, body: &str) -> hkdf::hmac::Hmac<sha2::Sha256> {
    use hkdf::hmac::{KeyInit, Mac};
    // The key is the secret's 16 characters, without the dashes.
    let key: String = secret.chars().filter(|c| *c != '-').collect();
    let mut m = <hkdf::hmac::Hmac<sha2::Sha256> as KeyInit>::new_from_slice(key.as_bytes()).expect("any key length");
    m.update(body.as_bytes());
    m
}

/// Whether `mac` (hex) is the HMAC of `body` under `secret`, compared in
/// constant time.
fn join_hmac_ok(secret: &str, body: &str, mac: &str) -> bool {
    use hkdf::hmac::Mac;
    let Ok(mac) = hex::decode(mac.trim()) else { return false };
    join_hmac(secret, body).verify_slice(&mac).is_ok()
}

/// The approving device's answer (hex HMAC-SHA256): `secret` binds the
/// account `trust` names to the machine whose keys are in `cert`.
pub fn join_mac(secret: &str, trust: &Trust, cert: &Cert) -> String {
    use hkdf::hmac::Mac;
    hex::encode(join_hmac(secret, &join_mac_body(trust, cert)).finalize().into_bytes())
}

/// What a page adding a machine in one click (aru-141) MACs under the
/// link's secret: the account it adds the machine to (its id: such an
/// account may have no root) and the machine's keys. Domain-separated
/// from [`join_mac_body`], so neither answer stands in for the other.
fn one_click_mac_body(account: &str, cert: &Cert) -> String {
    format!(
        "arugula one-click join v1\naccount {account}\ndevice {}\nnoise {}\nsign {}\n",
        cert.device, cert.noise, cert.sign
    )
}

/// A one-click Add's answer (hex HMAC-SHA256): `secret`, which only the
/// link carries, binds the account `account` to the machine whose keys are
/// in `cert`. The machine checks it before it saves the account control
/// names, so adding it takes the link, not the code alone.
pub fn one_click_mac(secret: &str, account: &str, cert: &Cert) -> String {
    use hkdf::hmac::Mac;
    hex::encode(join_hmac(secret, &one_click_mac_body(account, cert)).finalize().into_bytes())
}

/// Whether `mac` (hex) is [`one_click_mac`]'s, compared in constant time.
pub fn one_click_mac_ok(secret: &str, account: &str, cert: &Cert, mac: &str) -> bool {
    join_hmac_ok(secret, &one_click_mac_body(account, cert), mac)
}

/// Whether `mac` (hex) is [`join_mac`]'s, compared in constant time.
pub fn join_mac_ok(secret: &str, trust: &Trust, cert: &Cert, mac: &str) -> bool {
    join_hmac_ok(secret, &join_mac_body(trust, cert), mac)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kept answer is the one checking again gives: a valid signature, the
    /// bytes changed, the signature changed, another key, and junk, each
    /// asked twice (the second time from what's kept) and in between the
    /// others, against [`verify_now`].
    #[test]
    fn a_kept_check_answers_as_checking_again() {
        let (k, other) = (DeviceKeys::generate(), DeviceKeys::generate());
        let key = hex::encode(k.sign_public());
        let msg = format!("a body {}", crate::now_ms());
        let sig = hex::encode(k.signature(msg.as_bytes()));
        let mut bent = sig.clone().into_bytes();
        bent[10] = if bent[10] == b'0' { b'1' } else { b'0' };
        let bent = String::from_utf8(bent).unwrap();
        let cases: Vec<(&str, String, String, bool)> = vec![
            ("valid", key.clone(), msg.clone(), true),
            ("another body", key.clone(), format!("{msg}!"), false),
            ("one byte of the body", key.clone(), msg.replacen('a', "b", 1), false),
            ("another key", hex::encode(other.sign_public()), msg.clone(), false),
            ("junk key", "zz".into(), msg.clone(), false),
        ];
        for round in 0..2 {
            for (what, key, msg, want) in &cases {
                for (s, ok) in [(&sig, *want), (&bent, false), (&"00".to_owned(), false)] {
                    assert_eq!(verify_now(key, msg.as_bytes(), s), ok, "{what}, checked now");
                    assert_eq!(verify_hex(key, msg.as_bytes(), s), ok, "{what}, round {round}");
                }
            }
        }
    }

    /// What's kept stays bounded, the answers looked at most recently stay,
    /// and every answer kept is the one put.
    #[test]
    fn checks_kept_are_bounded() {
        let mut c = Checked { now: HashMap::new(), before: HashMap::new() };
        let k = |i: usize| Checked::key("key", format!("body {i}").as_bytes(), "sig");
        c.put(k(0), true);
        for i in 1..Checked::KEPT * 3 {
            c.put(k(i), i.is_multiple_of(3));
            // The first, looked at all along, stays.
            assert_eq!(c.get(&k(0)), Some(true));
            assert!(c.now.len() + c.before.len() <= Checked::KEPT);
        }
        for i in 1..Checked::KEPT * 3 {
            assert!(c.get(&k(i)).is_none_or(|ok| ok == (i.is_multiple_of(3))));
        }
        assert_eq!(c.get(&k(Checked::KEPT * 3 - 1)), Some((Checked::KEPT * 3 - 1).is_multiple_of(3)));
        assert_ne!(Checked::key("ab", b"c", "d"), Checked::key("a", b"bc", "d"));
    }

    fn root(account: &str) -> (DeviceKeys, Cert) {
        let k = DeviceKeys::generate();
        let mut c = Cert::new(&k, account, Kind::Browser, "laptop");
        c.sign_with(&k);
        (k, c)
    }

    #[test]
    fn join_secrets() {
        let (_, root) = root("acct");
        let k = DeviceKeys::generate();
        let machine = Cert::new(&k, "", Kind::Daemon, "box");
        let s = join_secret();
        assert_eq!(s.len(), 19);
        assert!(s.bytes().filter(|&b| b != b'-').all(|b| ALPHABET.contains(&b)));

        let trust = Trust { account: "acct".into(), root: root.device.clone() };
        let mac = join_mac(&s, &trust, &machine);
        assert!(join_mac_ok(&s, &trust, &machine, &mac));
        // Another account, another key, another secret: none check out.
        let theirs = Trust { account: "acct".into(), root: DeviceKeys::generate().id() };
        assert!(!join_mac_ok(&s, &theirs, &machine, &mac));
        let other = Cert::new(&DeviceKeys::generate(), "", Kind::Daemon, "box");
        assert!(!join_mac_ok(&s, &trust, &other, &mac));
        assert!(!join_mac_ok(&join_secret(), &trust, &machine, &mac));
        assert!(!join_mac_ok(&s, &trust, &machine, "zz"));
    }

    /// The page computes the same MAC (`web/src/shell/e2e/cert.ts`'s `joinMac`):
    /// fixed inputs, fixed answer.
    #[test]
    fn the_join_mac_is_fixed() {
        let trust = Trust { account: "a1".into(), root: "0123456789abcdef".into() };
        let c = Cert {
            v: 1,
            account: String::new(),
            device: "fedcba9876543210".into(),
            kind: Kind::Daemon,
            name: "box".into(),
            noise: "aa".into(),
            sign: "bb".into(),
            created: 0,
            approver: String::new(),
            sig: String::new(),
        };
        let mac = join_mac("ABCD-EFGH-JKMN-PQRS", &trust, &c);
        assert_eq!(mac, "21ec725fbc58f0e2aac0c21b84b6c9f99ca6f4a15bf48f5cf2d98598eaab135b");
        assert_eq!(mac, join_mac("ABCDEFGHJKMNPQRS", &trust, &c), "dashes aside");
    }

    /// A one-click Add's MAC binds the account and the machine's keys, and
    /// is no device approval's MAC; the page computes the same one
    /// (`web/src/shell/e2e/cert.ts`'s `oneClickMac`): fixed inputs, fixed
    /// answer.
    #[test]
    fn one_click_macs() {
        let k = DeviceKeys::generate();
        let machine = Cert::new(&k, "", Kind::Daemon, "box");
        let s = join_secret();
        let mac = one_click_mac(&s, "acct", &machine);
        assert!(one_click_mac_ok(&s, "acct", &machine, &mac));
        assert!(!one_click_mac_ok(&s, "other", &machine, &mac), "another account");
        let other = Cert::new(&DeviceKeys::generate(), "", Kind::Daemon, "box");
        assert!(!one_click_mac_ok(&s, "acct", &other, &mac), "another machine");
        assert!(!one_click_mac_ok(&join_secret(), "acct", &machine, &mac), "another secret");
        assert!(!one_click_mac_ok(&s, "acct", &machine, ""));
        let trust = Trust { account: "acct".into(), root: String::new() };
        assert!(!join_mac_ok(&s, &trust, &machine, &mac), "not a device's answer");

        let c = Cert {
            v: 1,
            account: String::new(),
            device: "fedcba9876543210".into(),
            kind: Kind::Daemon,
            name: "box".into(),
            noise: "aa".into(),
            sign: "bb".into(),
            created: 0,
            approver: String::new(),
            sig: String::new(),
        };
        let fixed = one_click_mac("ABCD-EFGH-JKMN-PQRS", "a1", &c);
        assert_eq!(fixed, one_click_mac("ABCDEFGHJKMNPQRS", "a1", &c), "dashes aside");
        assert_eq!(fixed, "a0c62e0470fc67adc99f47c76c949e79b2fea69157a992ffd89425de570bfd21");
    }

    #[test]
    fn join_codes() {
        let (_, c) = root("acct");
        let code = join_code(&c);
        assert_eq!(code.len(), 11);
        assert_eq!(normalize_code(&code.to_lowercase().replace('-', " ")).unwrap(), code);
    }
}
