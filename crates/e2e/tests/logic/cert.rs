//! `cert`: Ed25519 checks (`verify_hex`), certificates' and revocations'
//! bytes, and a certificate's form. Which devices an account trusts went
//! with device keys (#1007, #2334).

use arugula_e2e::{
    Cert, Kind, Revocation,
    cert::{join_proof_body, verify_hex},
};
use ed25519_dalek::{Verifier as _, VerifyingKey};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::harness::{Ctx, Example, Spec, cert, input, revoke};

pub const FILES: &[Spec] = &[
    Spec { module: "cert", name: "verify_hex", run: run_verify, make: verify },
    Spec { module: "cert", name: "bodies", run: run_bodies, make: bodies },
    Spec { module: "cert", name: "check_form", run: run_form, make: check_form },
];

const ACCT: &str = "acct";

// ---- verify_hex ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VerifyIn {
    sign: String,
    message: String,
    sig: String,
}

fn run_verify(_: &Ctx, v: &Value) -> anyhow::Result<Value> {
    let i: VerifyIn = input(v)?;
    Ok(json!({ "ok": verify_hex(&i.sign, i.message.as_bytes(), &i.sig) }))
}

fn verify() -> Example {
    let mut ex = Example::new(
        "cert",
        "verify_hex",
        run_verify,
        "Whether a signature is an Ed25519 public key's over a message: what every signed object here (a \
         certificate, a revocation, a roster, an approval, a run's event) is checked with. Strict Ed25519 \
         (RFC 8032 with ed25519-dalek's verify_strict): a non-canonical s, and a small-order (weak) public key, \
         are refused, even where a lax check would pass. Hex is read in either case; anything that isn't 32 \
         bytes of key and 64 of signature is refused, never an error.",
        &["arugula_e2e::cert::verify_hex"],
    )
    .shapes(
        "sign: the Ed25519 public key, hex; message: the signed bytes, as UTF-8 text; sig: the signature, hex",
        "ok: whether it verifies",
    );
    let k = ex.key("signer", 1);
    let other = ex.key("someone-else", 2);
    let msg = "arugula example message v1\nline two\n";
    let pk = hex::encode(k.sign_public());
    let sig = hex::encode(k.signature(msg.as_bytes()));
    let case = |ex: &mut Example, about: &str, sign: &str, message: &str, s: &str, ok: bool| {
        ex.case(about, json!({ "sign": sign, "message": message, "sig": s }), json!({ "ok": ok }));
    };
    case(&mut ex, "the signer's signature over the message", &pk, msg, &sig, true);
    case(
        &mut ex,
        "the same signature in upper-case hex: hex is read in either case",
        &pk,
        msg,
        &sig.to_uppercase(),
        true,
    );
    case(&mut ex, "the key in upper-case hex", &pk.to_uppercase(), msg, &sig, true);
    case(&mut ex, "one character of the message changed", &pk, &msg.replace("two", "twO"), &sig, false);
    case(&mut ex, "the message without its last newline", &pk, msg.trim_end(), &sig, false);
    case(&mut ex, "the message with a newline more", &pk, &format!("{msg}\n"), &sig, false);
    case(&mut ex, "another key", &hex::encode(other.sign_public()), msg, &sig, false);
    let theirs = hex::encode(other.signature(msg.as_bytes()));
    case(&mut ex, "another key's signature over the same message", &pk, msg, &theirs, false);
    case(&mut ex, "the signature cut to 63 bytes", &pk, msg, &sig[..126], false);
    case(&mut ex, "the signature with a byte more", &pk, msg, &format!("{sig}00"), false);
    case(&mut ex, "an odd number of hex digits", &pk, msg, &sig[..127], false);
    case(&mut ex, "a signature that isn't hex", &pk, msg, &format!("zz{}", &sig[2..]), false);
    case(&mut ex, "no signature", &pk, msg, "", false);
    case(&mut ex, "a key of 31 bytes", &pk[..62], msg, &sig, false);
    case(&mut ex, "no key", "", msg, &sig, false);
    // The first byte-repeated 32 bytes that aren't a point on the curve.
    let not_a_point = (0u8..=255).map(|b| [b; 32]).find(|b| VerifyingKey::from_bytes(b).is_err()).unwrap();
    case(&mut ex, "a key that isn't a point on the curve", &hex::encode(not_a_point), msg, &sig, false);
    // A small-order key: the identity, with R the identity and s zero, passes
    // a lax check for any message; a strict one refuses a weak key.
    let identity = {
        let mut b = [0u8; 32];
        b[0] = 1;
        b
    };
    let forged = hex::encode([identity, [0; 32]].concat());
    let lax = VerifyingKey::from_bytes(&identity).unwrap().verify(
        msg.as_bytes(),
        &ed25519_dalek::Signature::from_bytes(&hex::decode(&forged).unwrap().try_into().unwrap()),
    );
    assert!(lax.is_ok(), "a lax check would pass this one");
    case(
        &mut ex,
        "the identity as the key (small order), with R the identity and s zero: a lax check passes it for any \
         message; refused",
        &hex::encode(identity),
        msg,
        &forged,
        false,
    );
    // s + L: the same signature, malleated, isn't canonical.
    let malleated = {
        let mut b: [u8; 64] = hex::decode(&sig).unwrap().try_into().unwrap();
        let l: [u8; 32] = [
            0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10,
        ];
        let mut carry = 0u16;
        for i in 0..32 {
            let s = u16::from(b[32 + i]) + u16::from(l[i]) + carry;
            b[32 + i] = s as u8;
            carry = s >> 8;
        }
        assert_eq!(carry, 0);
        hex::encode(b)
    };
    case(&mut ex, "the signature malleated (s + L, so s isn't canonical)", &pk, msg, &malleated, false);
    ex
}

// ---- bodies ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BodyIn {
    #[serde(default)]
    cert: Option<String>,
    #[serde(default)]
    revocation: Option<String>,
    #[serde(default)]
    join_proof_at: Option<u64>,
}

fn run_bodies(ctx: &Ctx, v: &Value) -> anyhow::Result<Value> {
    let i: BodyIn = input(v)?;
    let body = match (i.cert, i.revocation, i.join_proof_at) {
        (Some(c), None, None) => ctx.get::<Cert>(&c)?.body(),
        (Some(c), None, Some(ms)) => join_proof_body(&ctx.get::<Cert>(&c)?, ms),
        (None, Some(r), None) => ctx.get::<Revocation>(&r)?.body(),
        _ => anyhow::bail!("one of cert or revocation"),
    };
    Ok(json!({ "body": body }))
}

fn bodies() -> Example {
    let mut ex = Example::new(
        "cert",
        "bodies",
        run_bodies,
        "The exact bytes a certificate's and a revocation's signature is over, and what a daemon signs when it \
         asks to join. Each first line is a domain of its own, frozen (#504: the rename to Arugula kept \
         \"illogical\"). A certificate's sig is its approver's signature over its body; a revocation's, its by's.",
        &["arugula_e2e::Cert::body", "arugula_e2e::Revocation::body", "arugula_e2e::cert::join_proof_body"],
    )
    .shapes(
        "cert: a certificate's label (with join_proof_at: the ms the daemon signs at, for its join proof), or \
         revocation: a revocation's label",
        "body: the signed text",
    );
    let root = ex.key("laptop", 1);
    let machine = ex.key("geek", 2);
    let rc = cert(&root, ACCT, Kind::Browser, "laptop", 1_000, &root);
    let dc = cert(&machine, ACCT, Kind::Daemon, "geek", 2_000, &root);
    let r = revoke(ACCT, &dc.device, 3_000, &root);
    for (l, c) in [("laptop", &rc), ("geek", &dc)] {
        ex.object(l, c);
    }
    ex.object("geek-revoked", &r);
    ex.computed("the root's certificate (self-signed: its approver is itself)", json!({ "cert": "laptop" }));
    ex.computed("a machine's, approved by the root", json!({ "cert": "geek" }));
    ex.computed("the machine taken off the account", json!({ "revocation": "geek-revoked" }));
    ex.computed("the machine's join proof at 2500 ms", json!({ "cert": "geek", "join_proof_at": 2_500 }));
    ex
}

// ---- check_form ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FormIn {
    cert: String,
}

fn run_form(ctx: &Ctx, v: &Value) -> anyhow::Result<Value> {
    let i: FormIn = input(v)?;
    Ok(json!({ "ok": ctx.get::<Cert>(&i.cert)?.check_form().is_ok() }))
}

fn check_form() -> Example {
    let mut ex = Example::new(
        "cert",
        "check_form",
        run_form,
        "Whether a certificate is well formed, which says nothing of its signature: version 1; account and \
         approver 1 to 64 of a-z, A-Z, 0-9, - and _; a name of 1 to 64 characters (not bytes), none a control \
         character; noise and sign 32 bytes of hex each; and a device id that is \
         hex(SHA-256(\"illogical device id\" || noise || sign))[..16], so control can't give one device another's \
         id.",
        &["arugula_e2e::Cert::check_form", "arugula_e2e::keys::device_id"],
    )
    .shapes("cert: a certificate's label", "ok: whether it's well formed");
    let k = ex.key("laptop", 1);
    let other = ex.key("other", 2);
    let good = cert(&k, ACCT, Kind::Browser, "laptop", 1_000, &k);
    let mut variants: Vec<(&str, &str, Cert, bool)> = vec![("good", "a root's certificate", good.clone(), true)];
    let with = |f: &dyn Fn(&mut Cert)| {
        let mut c = good.clone();
        f(&mut c);
        c
    };
    variants.extend([
        ("v2", "version 2", with(&|c| c.v = 2), false),
        ("account-space", "an account with a space", with(&|c| c.account = "ac ct".into()), false),
        ("account-empty", "no account", with(&|c| c.account = String::new()), false),
        ("account-64", "an account of 64 characters", with(&|c| c.account = "a".repeat(64)), true),
        ("account-65", "an account of 65 characters", with(&|c| c.account = "a".repeat(65)), false),
        ("account-dot", "an account with a dot", with(&|c| c.account = "a.b".into()), false),
        ("approver-empty", "no approver", with(&|c| c.approver = String::new()), false),
        ("name-empty", "no name", with(&|c| c.name = String::new()), false),
        ("name-newline", "a newline in the name", with(&|c| c.name = "lap\ntop".into()), false),
        ("name-tab", "a tab in the name", with(&|c| c.name = "lap\ttop".into()), false),
        ("name-64-chars", "a name of 64 characters, 128 bytes", with(&|c| c.name = "é".repeat(64)), true),
        ("name-65-chars", "a name of 65 characters", with(&|c| c.name = "a".repeat(65)), false),
        ("name-space", "a space in the name", with(&|c| c.name = "my laptop".into()), true),
        ("noise-short", "a noise key of 31 bytes", with(&|c| c.noise = "01".repeat(31)), false),
        ("noise-not-hex", "a noise key that isn't hex", with(&|c| c.noise = "zz".repeat(32)), false),
        (
            "sign-other",
            "another device's signing key, under this id",
            with(&|c| c.sign = hex::encode(other.sign_public())),
            false,
        ),
        ("device-other", "another device's id", with(&|c| c.device = other.id()), false),
        ("device-upper", "the id in upper case", with(&|c| c.device = c.device.to_uppercase()), false),
        ("sig-empty", "no signature: the form says nothing of it", with(&|c| c.sig = String::new()), true),
    ]);
    for (label, about, c, ok) in variants {
        ex.object(label, &c);
        ex.case(about, json!({ "cert": label }), json!({ "ok": ok }));
    }
    ex
}
