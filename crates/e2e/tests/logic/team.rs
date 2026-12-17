//! `team`: which versions change a team's owners and what an owner's
//! passkey signs for them (`owners`, DK7), the papers' bytes, and what an
//! *Ask me first* invite's one-time key proves. Who may sign which roster,
//! by their devices, went with device keys (#1007, #2334): a team's
//! members are control's word (aru-141).

use arugula_e2e::{
    DeviceKeys,
    team::{AskInvite, Invite, Member, Move, Redeem, Roster, Spent, TeamPin, TeamRole},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::harness::{Ctx, Example, Person, Spec, input, member, person};

pub const FILES: &[Spec] = &[
    Spec { module: "team", name: "owners", run: run_owners, make: owners },
    Spec { module: "team", name: "bodies", run: run_bodies, make: bodies },
    Spec { module: "team", name: "ask_invite", run: run_ask, make: ask_invite },
];

pub const TEAM: &str = "t1";

// ---- people ----

pub fn roster(version: u64, at: u64, members: Vec<Member>, by: &DeviceKeys) -> Roster {
    let mut r = Roster {
        v: 1,
        team: TEAM.into(),
        name: "Acme".into(),
        version,
        at,
        members,
        spent: vec![],
        redeem: None,
        by: String::new(),
        sig: String::new(),
    };
    r.sign_with(by);
    r
}

fn pin_of(p: &Person) -> Value {
    json!({ "team": TEAM, "founder": p.account, "founder_root": p.cert.device })
}

// ---- owners ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OwnersIn {
    prev: String,
    roster: String,
}

fn run_owners(ctx: &Ctx, v: &Value) -> anyhow::Result<Value> {
    let i: OwnersIn = input(v)?;
    let prev: Roster = ctx.get(&i.prev)?;
    let r: Roster = ctx.get(&i.roster)?;
    Ok(json!({ "changes_owners": r.changes_owners(&prev), "challenge": r.owner_challenge() }))
}

fn owners() -> Example {
    let mut ex = Example::new(
        "team",
        "owners",
        run_owners,
        "DK7 (aru-126): whether a roster version changes who the team's owners are since the version before \
         (someone made an owner, an owner removed or made an editor or a viewer, or an owner's entry moved to \
         another root), and the WebAuthn challenge an owner's passkey signs for such a version: SHA-256 of its \
         bytes (bodies), base64url without padding. The hub takes a version that changes the owners only with \
         that assertion, from an owner of the version before, checked against their passkey log (passkey). \
         Editors and viewers coming and going, a rename and the order of members change no owners.",
        &["arugula_e2e::team::Roster::changes_owners", "arugula_e2e::team::Roster::owner_challenge"],
    )
    .shapes(
        "prev: the version before's label; roster: the new version's label",
        "changes_owners: whether its owners (account and root) differ; challenge: its owner_challenge",
    );
    let alice = person(&mut ex, "alice", 1);
    let bob = person(&mut ex, "bob", 2);
    let mallory = person(&mut ex, "mallory", 3);
    use TeamRole::{Editor, Owner, Viewer};
    let a = member(&alice, Owner);
    let k = &alice.keys;
    let mut renamed = roster(2, 2_000, vec![a.clone(), member(&bob, Editor)], k);
    renamed.name = "Other".into();
    renamed.sign_with(k);
    let rosters = [
        ("v1", roster(1, 1_000, vec![a.clone(), member(&bob, Editor)], k)),
        ("v1-two-owners", roster(1, 1_000, vec![a.clone(), member(&bob, Owner)], k)),
        ("v2-bob-owner", roster(2, 2_000, vec![a.clone(), member(&bob, Owner)], k)),
        ("v2-bob-viewer", roster(2, 2_000, vec![a.clone(), member(&bob, Viewer)], k)),
        ("v2-bob-removed", roster(2, 2_000, vec![a.clone()], k)),
        ("v2-mallory-editor", roster(2, 2_000, vec![a.clone(), member(&bob, Editor), member(&mallory, Editor)], k)),
        ("v2-mallory-owner", roster(2, 2_000, vec![a.clone(), member(&bob, Editor), member(&mallory, Owner)], k)),
        ("v2-alice-editor", roster(2, 2_000, vec![member(&alice, Editor), member(&bob, Owner)], k)),
        (
            "v2-alice-elsewhere",
            roster(2, 2_000, vec![Member { root: mallory.cert.device.clone(), ..a.clone() }, member(&bob, Editor)], k),
        ),
        ("v2-reordered", roster(2, 2_000, vec![member(&bob, Editor), a.clone()], k)),
        ("v2-renamed", renamed),
    ];
    for (l, r) in &rosters {
        ex.object(l, r);
    }
    let get = |l: &str| rosters.iter().find(|(x, _)| *x == l).map(|(_, r)| r.clone()).unwrap();
    for (about, prev, r) in [
        ("an editor made an owner", "v1", "v2-bob-owner"),
        ("an editor made a viewer", "v1", "v2-bob-viewer"),
        ("an editor removed", "v1", "v2-bob-removed"),
        ("an editor added", "v1", "v2-mallory-editor"),
        ("an owner added", "v1", "v2-mallory-owner"),
        ("the only owner made an editor, another an owner", "v1", "v2-alice-editor"),
        ("an owner's entry moved to another root", "v1", "v2-alice-elsewhere"),
        ("the same members in another order", "v1", "v2-reordered"),
        ("a rename", "v1", "v2-renamed"),
        ("one of two owners made an editor", "v1-two-owners", "v1"),
        ("one of two owners removed", "v1-two-owners", "v2-bob-removed"),
    ] {
        let (p, n) = (get(prev), get(r));
        ex.case(
            about,
            json!({ "prev": prev, "roster": r }),
            json!({ "changes_owners": n.changes_owners(&p), "challenge": n.owner_challenge() }),
        );
    }
    ex
}

/// An invite `by` signs, and its one-time key.
fn invite(role: TeamRole, expires: u64, one: &DeviceKeys, by: &DeviceKeys) -> Invite {
    let mut inv = Invite {
        team: TEAM.into(),
        role,
        expires,
        key: hex::encode(one.sign_public()),
        by: String::new(),
        sig: String::new(),
    };
    inv.sign_with(by);
    inv
}

/// `new` redeems `inv` with its one-time key `k`, writing the version after `prev`.
fn redeem(prev: &Roster, inv: &Invite, k: &DeviceKeys, new: Member, at: u64) -> Roster {
    let mut members = prev.members.clone();
    members.push(new.clone());
    let mut spent = prev.spent.clone();
    spent.push(Spent { key: inv.key.clone(), expires: inv.expires });
    let version = prev.version + 1;
    let proof = hex::encode(k.signature(inv.redeem_body(version, &new).as_bytes()));
    let mut r = Roster {
        v: 2,
        version,
        at,
        members,
        spent,
        redeem: Some(Redeem { invite: inv.clone(), proof }),
        ..prev.clone()
    };
    r.sign_redeem(k);
    r
}

// ---- bodies ----

#[derive(Deserialize)]
#[serde(tag = "of", rename_all = "snake_case", deny_unknown_fields)]
enum BodyIn {
    Roster { roster: String },
    Invite { invite: String },
    Redeem { invite: String, version: u64, member: Member },
    AskInvite { invite: String },
    Ask { invite: String, account: String, root: String },
    Move { daemon: String, team: Option<TeamPin>, at: u64 },
}

fn run_bodies(ctx: &Ctx, v: &Value) -> anyhow::Result<Value> {
    let body = match input::<BodyIn>(v)? {
        BodyIn::Roster { roster } => ctx.get::<Roster>(&roster)?.body(),
        BodyIn::Invite { invite } => ctx.get::<Invite>(&invite)?.body(),
        BodyIn::Redeem { invite, version, member } => ctx.get::<Invite>(&invite)?.redeem_body(version, &member),
        BodyIn::AskInvite { invite } => ctx.get::<AskInvite>(&invite)?.body(),
        BodyIn::Ask { invite, account, root } => ctx.get::<AskInvite>(&invite)?.ask_body(&account, &root),
        BodyIn::Move { daemon, team, at } => Move::body(&daemon, team.as_ref(), at),
    };
    Ok(json!({ "body": body }))
}

fn bodies() -> Example {
    let mut ex = Example::new(
        "team",
        "bodies",
        run_bodies,
        "The exact bytes each team paper's signature is over. A roster's sig is its by's over its body (by is a \
         device id, or for a redeeming version the one-time key, hex); an invite's, the owner's device's; a \
         redeem's proof, the one-time key's over the redeem body; an Ask me first invite's, the owner's device's, \
         and its proof, the one-time key's over the ask body; a move's, a device of the machine's own account. v1 rosters carry no spent or redeem lines, so older daemons check \
         them. The first lines are frozen (#504).",
        &[
            "arugula_e2e::team::Roster::body",
            "arugula_e2e::team::Invite::body",
            "arugula_e2e::team::Invite::redeem_body",
            "arugula_e2e::team::AskInvite::body",
            "arugula_e2e::team::AskInvite::ask_body",
            "arugula_e2e::team::Move::body",
        ],
    )
    .shapes(
        "of: which paper (roster, invite, redeem, ask_invite, ask, move), and what it needs: a roster's or an \
         invite's label; redeem: the invite, the version and the member; ask: the invite, the account and its \
         root; move: the daemon's id, the team it moves into (a pin, or null for its own account) and at",
        "body: the signed text",
    );
    let alice = person(&mut ex, "alice", 1);
    let bob = person(&mut ex, "bob", 2);
    let k = ex.key("one-time", 30);
    let inv = invite(TeamRole::Editor, 10_000, &k, &alice.keys);
    ex.object("invite", &inv);
    let v1 = roster(1, 1_000, vec![member(&alice, TeamRole::Owner)], &alice.keys);
    ex.object("v1", &v1);
    ex.object("v2-redeemed", &redeem(&v1, &inv, &k, member(&bob, TeamRole::Editor), 2_000));
    let mut ask = AskInvite {
        team: TEAM.into(),
        role: TeamRole::Owner,
        made: 1_000,
        expires: 2_000,
        key: hex::encode(k.sign_public()),
        by: String::new(),
        sig: String::new(),
    };
    ask.sign_with(&alice.keys);
    ex.object("ask-invite", &ask);
    let pin: TeamPin = serde_json::from_value(pin_of(&alice)).unwrap();
    ex.computed("a v1 roster", json!({ "of": "roster", "roster": "v1" }));
    ex.computed(
        "a v2 roster an invitee wrote: spent and redeem lines, by the one-time key",
        json!({ "of": "roster", "roster": "v2-redeemed" }),
    );
    ex.computed("a presigned invite", json!({ "of": "invite", "invite": "invite" }));
    ex.computed(
        "what the one-time key signs for bob at version 2",
        json!({ "of": "redeem", "invite": "invite", "version": 2, "member": member(&bob, TeamRole::Editor) }),
    );
    ex.computed("an Ask me first invite", json!({ "of": "ask_invite", "invite": "ask-invite" }));
    ex.computed(
        "what its one-time key signs for bob",
        json!({ "of": "ask", "invite": "ask-invite", "account": "bob", "root": bob.cert.device }),
    );
    ex.computed(
        "a machine moved into the team",
        json!({ "of": "move", "daemon": "d30b9802b6365451", "team": pin, "at": 5_000 }),
    );
    ex.computed(
        "a machine moved back to its account",
        json!({ "of": "move", "daemon": "d30b9802b6365451", "team": null, "at": 6_000 }),
    );
    ex
}

// ---- ask invites ----

#[derive(Deserialize)]
#[serde(tag = "check", rename_all = "snake_case", deny_unknown_fields)]
enum AskIn {
    Proves { invite: String, account: String, root: String, proof: String },
}

fn run_ask(ctx: &Ctx, v: &Value) -> anyhow::Result<Value> {
    Ok(match input::<AskIn>(v)? {
        AskIn::Proves { invite, account, root, proof } => {
            json!({ "ok": ctx.get::<AskInvite>(&invite)?.proves(&account, &root, &proof) })
        }
    })
}

fn ask_invite() -> Example {
    let mut ex = Example::new(
        "team",
        "ask_invite",
        run_ask,
        "An Ask me first invite (#762) names a one-time key whose private half is only in the link; whoever uses \
         the link proves they hold it by signing their account and root with that key, and an owner then admits \
         them with the next roster. proves: the one-time key's signature over exactly that account and root, so \
         control can't move a proof to an account of its own. Its domain is its own, so it never reads as a \
         presigned invite.",
        &["arugula_e2e::team::AskInvite::proves"],
    )
    .shapes("check: proves (invite, account, root, proof)", "ok");
    let alice = person(&mut ex, "alice", 1);
    let bob = person(&mut ex, "bob", 2);
    let mallory = person(&mut ex, "mallory", 3);
    let k = ex.key("one-time", 30);
    let mut inv = AskInvite {
        team: TEAM.into(),
        role: TeamRole::Owner,
        made: 1_000,
        expires: 2_000,
        key: hex::encode(k.sign_public()),
        by: String::new(),
        sig: String::new(),
    };
    inv.sign_with(&alice.keys);
    ex.object("owner-invite", &inv);
    let proof = hex::encode(k.signature(inv.ask_body("bob", &bob.cert.device).as_bytes()));
    let forged = hex::encode(mallory.keys.signature(inv.ask_body("mallory", &mallory.cert.device).as_bytes()));
    let proves = |ex: &mut Example, about: &str, account: &str, root: &str, p: &str, ok: bool| {
        ex.case(
            about,
            json!({ "check": "proves", "invite": "owner-invite", "account": account, "root": root, "proof": p }),
            json!({ "ok": ok }),
        );
    };
    proves(&mut ex, "bob's proof, for bob and his root", "bob", &bob.cert.device, &proof, true);
    proves(&mut ex, "bob's proof, moved to mallory", "mallory", &mallory.cert.device, &proof, false);
    proves(&mut ex, "bob's proof, moved to another root of bob's", "bob", &mallory.cert.device, &proof, false);
    proves(&mut ex, "mallory's proof signed without the link's key", "mallory", &mallory.cert.device, &forged, false);
    ex
}
