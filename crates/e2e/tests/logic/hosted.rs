//! `hosted`: hosted machines (M178), enrolled into one project by control
//! under that project's delegation: the papers' bytes, what the hub signs
//! (a machine's certificate, with control's hosted key), and project
//! owners' names. Checking a delegation against owners' devices went with
//! device keys (#1007, #2334).

use arugula_e2e::{
    DeviceKeys,
    hosted::{Delegation, DelegationClosed, DelegationRevoke, HostedCert, HostedKey, Owner, enroll_proof_body},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::harness::{Ctx, Example, Spec, input, person};

pub const FILES: &[Spec] = &[
    Spec { module: "hosted", name: "bodies", run: run_bodies, make: bodies },
    Spec { module: "hosted", name: "sign", run: run_sign, make: signing },
    Spec { module: "hosted", name: "owner", run: run_owner, make: owners },
];

/// Control's hosted key from byte `n`, noted in the file.
fn hosted_key(ex: &mut Example, label: &str, n: u8) -> HostedKey {
    let k = HostedKey::from_seed(&[n; 32]);
    ex.key_value(label, json!({ "seed": hex::encode([n; 32]), "sign": k.public() }));
    k
}

/// A delegation, signed by `by` as an owner's device signed one before
/// device keys went.
fn delegation(project: &str, owner: &str, key: &HostedKey, at: u64, by: &DeviceKeys) -> Delegation {
    let mut d = Delegation {
        project: project.into(),
        owner: owner.into(),
        key: key.public(),
        at,
        by: by.id(),
        sig: String::new(),
    };
    d.sig = hex::encode(by.signature(d.body().as_bytes()));
    d
}

/// `by`'s revoke of `d` at `at`, signed as before device keys went.
fn revoke(d: &Delegation, at: u64, by: &DeviceKeys) -> DelegationRevoke {
    let mut r =
        DelegationRevoke { project: d.project.clone(), delegation: d.id(), at, by: by.id(), sig: String::new() };
    r.sig = hex::encode(by.signature(r.body().as_bytes()));
    r
}

fn machine(d: &Delegation, workspace: &str, k: &DeviceKeys, created: u64, key: &HostedKey) -> HostedCert {
    let mut c =
        HostedCert::new(d, workspace, "box", &hex::encode(k.noise_public), &hex::encode(k.sign_public()), created);
    key.sign(&mut c);
    c
}

// ---- bodies ----

#[derive(Deserialize)]
#[serde(tag = "of", rename_all = "snake_case", deny_unknown_fields)]
enum BodyIn {
    Delegation { delegation: String },
    Revoke { revoke: String },
    Closed { closed: String },
    Machine { cert: String },
    EnrollProof { credential: String, noise: String, sign: String, ms: u64 },
}

fn run_bodies(ctx: &Ctx, v: &Value) -> anyhow::Result<Value> {
    Ok(match input::<BodyIn>(v)? {
        BodyIn::Delegation { delegation } => {
            let d: Delegation = ctx.get(&delegation)?;
            json!({ "body": d.body(), "id": d.id() })
        }
        BodyIn::Revoke { revoke } => json!({ "body": ctx.get::<DelegationRevoke>(&revoke)?.body() }),
        BodyIn::Closed { closed } => json!({ "body": ctx.get::<DelegationClosed>(&closed)?.body() }),
        BodyIn::Machine { cert } => json!({ "body": ctx.get::<HostedCert>(&cert)?.body() }),
        BodyIn::EnrollProof { credential, noise, sign, ms } => {
            json!({ "body": enroll_proof_body(&credential, &noise, &sign, ms) })
        }
    })
}

fn bodies() -> Example {
    let mut ex = Example::new(
        "hosted",
        "bodies",
        run_bodies,
        "The exact bytes of a hosted machine's papers. A delegation: an owner's device said control may enroll \
         hosted machines into a project with its hosted key, until revoked (since aru-141 control makes one \
         itself, by control); its sig was that device's over the body, and its id is the first 16 bytes of \
         SHA-256 over the body, hex. A revoke names the delegation by \
         that id. Control's word that a delegation ended is signed with the key the delegation names, and its at \
         is control's. A machine's certificate is signed with that key too. A machine signs an enroll \
         proof with its own key: the SHA-256 (hex) of the ticket or sandbox id it enrolls with, so the proof \
         can't move to another enrollment and the credential isn't in it.",
        &[
            "arugula_e2e::hosted::Delegation::body",
            "arugula_e2e::hosted::Delegation::id",
            "arugula_e2e::hosted::DelegationRevoke::body",
            "arugula_e2e::hosted::DelegationClosed::body",
            "arugula_e2e::hosted::HostedCert::body",
            "arugula_e2e::hosted::enroll_proof_body",
        ],
    )
    .shapes(
        "of: delegation (delegation: a label), revoke (revoke), closed (closed), machine (cert), or enroll_proof \
         (credential, noise, \
         sign, ms)",
        "body: the signed text; id: a delegation's",
    );
    let alice = person(&mut ex, "alice", 1);
    let key = hosted_key(&mut ex, "control-hosted-key", 50);
    let boxk = ex.key("box", 2);
    let d = delegation("prj_1", "account:alice", &key, 2_000, &alice.keys);
    ex.object("delegation", &d);
    ex.object("team-delegation", &delegation("prj_2", "team:t1", &key, 2_000, &alice.keys));
    ex.object("revoke", &revoke(&d, 4_000, &alice.keys));
    ex.object("closed", &key.close(&d, 4_000));
    ex.object("machine", &machine(&d, "hw_1", &boxk, 3_000, &key));
    ex.computed("an account's project's delegation", json!({ "of": "delegation", "delegation": "delegation" }));
    ex.computed("a team's project's", json!({ "of": "delegation", "delegation": "team-delegation" }));
    ex.computed("its revoke", json!({ "of": "revoke", "revoke": "revoke" }));
    ex.computed("control's word that it ended", json!({ "of": "closed", "closed": "closed" }));
    ex.computed("a machine's certificate", json!({ "of": "machine", "cert": "machine" }));
    let credential = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(b"ticket-of-the-example"));
    ex.computed(
        "a machine's enroll proof",
        json!({ "of": "enroll_proof", "credential": credential, "noise": hex::encode(boxk.noise_public),
                "sign": hex::encode(boxk.sign_public()), "ms": 3_000 }),
    );
    ex
}

// ---- the hub's signing ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SignIn {
    seed: String,
    delegation: String,
    workspace: String,
    name: String,
    noise: String,
    sign: String,
    created: u64,
}

fn run_sign(ctx: &Ctx, v: &Value) -> anyhow::Result<Value> {
    let i: SignIn = input(v)?;
    let seed: [u8; 32] = hex::decode(&i.seed)?.try_into().map_err(|_| anyhow::anyhow!("a seed is 32 bytes"))?;
    let key = HostedKey::from_seed(&seed);
    let d: Delegation = ctx.get(&i.delegation)?;
    let mut c = HostedCert::new(&d, &i.workspace, &i.name, &i.noise, &i.sign, i.created);
    key.sign(&mut c);
    Ok(json!({ "public": key.public(), "cert": c, "form_ok": c.check_form().is_ok() }))
}

fn signing() -> Example {
    let mut ex = Example::new(
        "hosted",
        "sign",
        run_sign,
        "What the hub signs when it enrolls a hosted machine: its certificate under the project's delegation \
         (the project, the owner and the delegation's id from it; the device id from the machine's keys, or \
         empty when they aren't 32 bytes of hex each), with control's hosted key, an Ed25519 key from a 32-byte \
         seed. Ed25519 is deterministic, so a hub written anew must make these bytes exactly. form_ok is \
         HostedCert::check_form: the ids tokens, the owner team:<id> or account:<id>, a name of 1 to 64 \
         characters with no control character, and the device id its keys'.",
        &[
            "arugula_e2e::hosted::HostedKey::from_seed",
            "arugula_e2e::hosted::HostedKey::public",
            "arugula_e2e::hosted::HostedKey::sign",
            "arugula_e2e::hosted::HostedCert::new",
            "arugula_e2e::hosted::HostedCert::check_form",
        ],
    )
    .shapes(
        "seed: the hosted key's seed, hex; delegation: a label; workspace, name, noise, sign: the machine's; created: ms",
        "public: the hosted key's public half, hex; cert: the signed certificate; form_ok",
    );
    let alice = person(&mut ex, "alice", 1);
    let key = hosted_key(&mut ex, "control-hosted-key", 50);
    let boxk = ex.key("box", 2);
    let d = delegation("prj_1", "account:alice", &key, 2_000, &alice.keys);
    ex.object("delegation", &d);
    ex.object("team-delegation", &delegation("prj_2", "team:t1", &key, 2_000, &alice.keys));
    let (noise, sign) = (hex::encode(boxk.noise_public), hex::encode(boxk.sign_public()));
    let seed = hex::encode([50u8; 32]);
    let mut case = |about: &str, d: &str, ws: &str, name: &str, noise: &str, sign: &str, ok: bool| {
        let got = ex.computed(
            about,
            json!({ "seed": seed, "delegation": d, "workspace": ws, "name": name, "noise": noise, "sign": sign,
                    "created": 3_000 }),
        );
        assert_eq!(got["form_ok"], json!(ok), "{about}");
    };
    case("a box of an account's project", "delegation", "hw_1", "box", &noise, &sign, true);
    case("a box of a team's project", "team-delegation", "hw_2", "box", &noise, &sign, true);
    case("another workspace's", "delegation", "hw_3", "build box", &noise, &sign, true);
    case("keys that aren't hex: no device id", "delegation", "hw_1", "box", "zz", &sign, false);
    case("a newline in the name", "delegation", "hw_1", "box\nx", &noise, &sign, false);
    case("a space in the workspace", "delegation", "hw 1", "box", &noise, &sign, false);
    ex
}

// ---- owner ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OwnerIn {
    owner: String,
}

fn run_owner(_: &Ctx, v: &Value) -> anyhow::Result<Value> {
    let i: OwnerIn = input(v)?;
    Ok(json!({ "owner": Owner::parse(&i.owner).map(|o| o.as_string()) }))
}

fn owners() -> Example {
    let mut ex = Example::new(
        "hosted",
        "owner",
        run_owner,
        "Who a project belongs to, as delegations and hosted certificates sign it: team:<id> or account:<id>, the \
         id 1 to 64 of a-z, A-Z, 0-9, - and _.",
        &["arugula_e2e::hosted::Owner::parse", "arugula_e2e::hosted::Owner::as_string"],
    )
    .shapes("owner: the text", "owner: it again, or null when it isn't one");
    for (s, ok) in [
        ("team:t1", true),
        ("account:acct_1-x", true),
        ("org:acme", false),
        ("team:", false),
        ("team:a b", false),
        ("team:t1:x", false),
        ("team", false),
        ("Team:t1", false),
        (&*format!("account:{}", "a".repeat(64)), true),
        (&*format!("account:{}", "a".repeat(65)), false),
    ] {
        ex.case(&format!("{s:?}"), json!({ "owner": s }), json!({ "owner": ok.then_some(s) }));
    }
    ex
}
