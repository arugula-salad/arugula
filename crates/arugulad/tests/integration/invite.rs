//! #233: inviting a person into a session. `POST /api/invite` grants the
//! role and pushes that person alone, and says how it went from what the
//! subscriptions did: a tailnet guest through this daemon's own push, an
//! account through a control of the test's own (`Fake`), which routes,
//! refuses and relays as the real one does. Team pins come from the
//! owner's browser; the daemon checks the roster against the pin itself.

// Over the daemon's Unix socket; Windows gets its named pipe in M56 (#219).
#![cfg(unix)]

use crate::agentd;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
    time::Duration,
};

use agentd::*;
#[cfg(feature = "labs")]
use arugula_e2e::channel::{Channel, Initiator, Msg, Refusal, RequestHead, prologue};
use arugula_e2e::{
    Cert, DeviceKeys, Kind,
    push::PushSub,
    team::{AccountCerts, Member, Roster, TeamPin, TeamRole},
};
use base64::Engine;
#[cfg(feature = "labs")]
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
#[cfg(feature = "labs")]
use tokio_tungstenite::tungstenite::Message;

const OWNER: &str = "me@example.com";
const FRIEND: &str = "friend@example.com";
const OTHER: &str = "other@example.com";

fn tailnet_daemon(env: &[(&str, &str)]) -> Daemon {
    let args = ["--owner", OWNER, "--tailscale-socket", "/nonexistent/sock"];
    Daemon::child_env(&args, env)
}

/// The first pane, and its session.
fn first(d: &Daemon) -> (u64, u64) {
    let p = &d.get("/api/panes")[0];
    (p["id"].as_u64().unwrap(), p["session"].as_u64().unwrap())
}

fn share(d: &Daemon, session: u64, login: &str, role: &str) {
    d.post("/api/acl", json!({ "session": session, "principal": format!("tailnet:{login}"), "role": role }));
}

fn invite(d: &Daemon, body: Value) -> (u16, Value) {
    let (status, text) = d.raw("POST", "/api/invite", Some(body));
    (status, serde_json::from_str(&text).unwrap_or(Value::String(text)))
}

#[test]
fn a_re_invite_pushes_that_guest_alone() {
    let d = tailnet_daemon(&[]);
    let (pane, session) = first(&d);
    share(&d, session, FRIEND, "viewer");
    share(&d, session, OTHER, "editor");
    let owner = Phone::subscribe(&d);
    let friend = Phone::subscribe_as(&d, Some(FRIEND));
    let other = Phone::subscribe_as(&d, Some(OTHER));
    // Someone else here who asked to hear about everything (M29).
    let (status, _) = d.raw_as(OTHER, "POST", "/api/notify", Some(json!({ "on": true })));
    assert_eq!(status, 200);

    // The push service answers while the invite waits on it.
    let (msg, (status, r)) = std::thread::scope(|s| {
        let phone = s.spawn(|| friend.next());
        let r = invite(&d, json!({ "session": session, "who": FRIEND, "note": "take a look at the flaky test" }));
        (phone.join().unwrap(), r)
    });
    assert_eq!(status, 200, "{r}");
    assert_eq!((r["delivery"].as_str(), r["grant"]["granted"].as_bool()), (Some("sent"), Some(false)), "{r}");
    assert!(msg["tag"].as_str().unwrap().starts_with("invite-"), "{msg}");
    assert_eq!(msg["tag"], format!("invite-{}", r["invite"].as_str().unwrap()));
    assert_eq!(msg["pane"], pane, "opens at the session's first pane");
    assert!(msg["title"].as_str().unwrap().contains("brought you into"), "{msg}");
    assert_eq!(msg["body"], "take a look at the flaky test");
    // Exactly one, and to nobody else: not the owner, not someone who
    // opted in to everything.
    assert!(friend.quiet(1500), "one push");
    assert!(owner.quiet(200) && other.quiet(200), "nobody else");

    // A push service that doesn't take it: not sent, though it was tried.
    drop(friend);
    let (status, r) = invite(&d, json!({ "session": session, "who": FRIEND }));
    assert_eq!(status, 200, "{r}");
    assert_eq!(
        (r["delivery"].as_str(), r["reason"].as_str()),
        (Some("unreachable"), Some("their push service turned it down"))
    );
}

/// A follow invite's push says whose window to follow (#1473): the owner's
/// clients show in presence as `owner`. A plain one says nothing.
#[test]
fn a_follow_invite_names_whom_to_follow() {
    let d = tailnet_daemon(&[]);
    let (_, session) = first(&d);
    share(&d, session, FRIEND, "viewer");
    let friend = Phone::subscribe_as(&d, Some(FRIEND));
    for follow in [true, false] {
        let (msg, (status, r)) = std::thread::scope(|s| {
            let phone = s.spawn(|| friend.next());
            let r = invite(&d, json!({ "session": session, "who": FRIEND, "follow": follow }));
            (phone.join().unwrap(), r)
        });
        assert_eq!(status, 200, "{r}");
        assert_eq!(msg["session"], session, "{msg}");
        assert_eq!(msg.get("follow").cloned(), follow.then(|| json!("owner")), "{msg}");
    }
}

#[test]
fn a_fresh_guest_is_granted_and_unreachable() {
    let d = tailnet_daemon(&[]);
    let (_, session) = first(&d);
    let (status, r) = invite(&d, json!({ "session": session, "who": format!("tailnet:{FRIEND}"), "role": "editor" }));
    assert_eq!(status, 200, "{r}");
    assert_eq!(r["delivery"], "unreachable");
    assert_eq!(r["reason"], "they haven't turned on notifications here");
    assert_eq!(r["grant"]["granted"], true);
    let grants = d.get("/api/acl")["grants"].clone();
    let g = grants.as_array().unwrap().iter().find(|g| g["principal"] == format!("tailnet:{FRIEND}")).unwrap();
    assert_eq!((g["session"].as_u64(), g["role"].as_str()), (Some(session), Some("editor")));
    assert!(g["from"].is_object(), "from now on, by default: {g}");
}

#[test]
fn who_may_invite_whom_and_as_what() {
    let d = tailnet_daemon(&[]);
    let (_, session) = first(&d);
    share(&d, session, FRIEND, "editor");

    // Only the owner invites.
    let (status, body) = d.raw_as(FRIEND, "POST", "/api/invite", Some(json!({ "session": session, "who": OTHER })));
    assert_eq!(status, 403, "{body}");
    let (status, _) = d.raw_as(FRIEND, "POST", "/api/team-pins", Some(json!({ "pins": {} })));
    assert_eq!(status, 403);
    // Never as an owner.
    let (status, r) = invite(&d, json!({ "session": session, "who": format!("tailnet:{OTHER}"), "role": "owner" }));
    assert_eq!(status, 400, "{r}");
    // A stranger isn't nameable.
    let (status, r) = invite(&d, json!({ "session": session, "who": "sam" }));
    assert_eq!(status, 404, "{r}");
    assert!(
        r["error"]
            .as_str()
            .unwrap()
            .contains("share once from the web (it checks their fingerprint), then invite works")
    );
    // Not lower than they hold.
    let (status, r) = invite(&d, json!({ "session": session, "who": FRIEND, "role": "viewer" }));
    assert_eq!(status, 409, "{r}");
    assert!(r["error"].as_str().unwrap().contains("revoke first"), "{r}");
    // Driving is an editor's.
    let (status, _) = invite(&d, json!({ "session": session, "who": FRIEND, "drive_minutes": 5 }));
    assert_eq!(status, 400);
    let (status, _) = invite(&d, json!({ "session": session, "who": FRIEND, "role": "editor", "drive_minutes": 0 }));
    assert_eq!(status, 400);
    // A pane elsewhere.
    let (status, _) = invite(&d, json!({ "session": session, "who": FRIEND, "role": "editor", "pane": 999 }));
    assert_eq!(status, 404);
    // Nothing was granted by any of that.
    let grants = d.get("/api/acl")["grants"].clone();
    assert_eq!(grants.as_array().unwrap().len(), 1, "{grants}");
}

#[test]
fn drive_trusts_a_guest_for_so_long() {
    // A minute of trust is a second and a half here.
    let d = tailnet_daemon(&[("ARUGULA_TRUST_MINUTE_MS", "1500")]);
    let (pane, session) = first(&d);
    let send = || d.raw_as(FRIEND, "POST", &format!("/api/panes/{pane}/send"), Some(json!({ "text": "true" }))).0;
    share(&d, session, FRIEND, "editor");
    assert_eq!(send(), 403, "the owner's own machine");
    let (status, r) = invite(&d, json!({ "session": session, "who": FRIEND, "role": "editor", "drive_minutes": 1 }));
    assert_eq!(status, 200, "{r}");
    assert_eq!((r["drive"].as_bool(), r["grant"]["granted"].as_bool()), (Some(true), Some(false)));
    assert_eq!(send(), 200);
    std::thread::sleep(Duration::from_millis(1700));
    assert_eq!(send(), 403, "expired");
}

// ---------------------------------------------------------------- control

/// What the test's control knows. It routes to the daemon only the
/// accounts in `routed` (as if teammates, or they accepted), hands over
/// subscriptions only of those it routes and the daemon let in, and
/// refuses to relay to anyone else (or to anyone, with `refuse`).
#[derive(Default)]
struct Fake {
    own: Vec<Cert>,
    /// The daemon's own team (a team daemon): its rosters and certificates.
    team: Option<(Vec<Roster>, AccountCerts)>,
    /// Control says the machine is the team's box (Arugula #1182), whose
    /// team's owners own it (#1180).
    team_box: bool,
    /// Teams it may ask about.
    teams: BTreeMap<String, (Vec<Roster>, AccountCerts)>,
    people: BTreeMap<String, (String, Cert)>,
    routed: BTreeSet<String>,
    published: Vec<String>,
    subs: Vec<PushSub>,
    refuse: bool,
    relayed: Vec<(String, Vec<u8>)>,
}

type Shared = Arc<Mutex<Fake>>;

fn serve(fake: Shared) -> String {
    use axum::{
        Json, Router,
        extract::{Query, State},
        http::StatusCode,
        routing::{get, post},
    };
    type Q = Query<BTreeMap<String, String>>;
    let app = Router::new()
        .route(
            "/api/daemon/trust",
            get(|State(f): State<Shared>| async move {
                let f = f.lock().unwrap();
                Json(json!({ "certs": f.own, "revocations": [], "team_box": f.team_box }))
            }),
        )
        .route(
            "/api/daemon/team",
            get(|State(f): State<Shared>, Query(q): Q| async move {
                let since: u64 = q.get("since").and_then(|s| s.parse().ok()).unwrap_or(0);
                let f = f.lock().unwrap();
                let (rosters, certs) = f.team.clone().unwrap_or_default();
                let rosters: Vec<Roster> = rosters.into_iter().filter(|r| r.version > since).collect();
                Json(json!({ "locked": false, "rosters": rosters, "certs": certs }))
            }),
        )
        .route(
            "/api/daemon/teams",
            get(|State(f): State<Shared>, Query(q): Q| async move {
                let f = f.lock().unwrap();
                let mut out = serde_json::Map::new();
                for id in q.get("ids").map(String::as_str).unwrap_or("").split(',') {
                    if let Some((rosters, certs)) = f.teams.get(id) {
                        out.insert(id.into(), json!({ "locked": false, "rosters": rosters, "certs": certs }));
                    }
                }
                Json(Value::Object(out))
            }),
        )
        .route(
            "/api/daemon/peers",
            get(|State(f): State<Shared>, Query(q): Q| async move {
                let f = f.lock().unwrap();
                let mut out = serde_json::Map::new();
                for a in q.get("accounts").map(String::as_str).unwrap_or("").split(',') {
                    if let Some((name, root)) = f.people.get(a).filter(|_| a == "a1" || f.routed.contains(a)) {
                        out.insert(a.into(), json!({ "name": name, "certs": [root], "revocations": [] }));
                    }
                }
                Json(Value::Object(out))
            }),
        )
        .route(
            "/api/daemon/access",
            post(|State(f): State<Shared>, Json(b): Json<Value>| async move {
                f.lock().unwrap().published = serde_json::from_value(b["accounts"].clone()).unwrap();
                Json(json!({}))
            }),
        )
        .route(
            "/api/daemon/push-subs",
            get(|State(f): State<Shared>| async move {
                let f = f.lock().unwrap();
                let served = |a: &String| f.routed.contains(a) && f.published.contains(a);
                let subs: Vec<&PushSub> = f.subs.iter().filter(|s| served(&s.account)).collect();
                // As control says it (aru-141): each account it serves, by
                // the role a machine token would give it. None of them owns
                // this machine, so any role is their account here: `guest`.
                let roles: serde_json::Map<String, Value> =
                    subs.iter().map(|s| (s.account.clone(), json!("guest"))).collect();
                Json(json!({ "subs": subs, "roles": roles }))
            }),
        )
        .route(
            "/api/daemon/push",
            post(|State(f): State<Shared>, Json(b): Json<Value>| async move {
                let mut f = f.lock().unwrap();
                let endpoint = b["endpoint"].as_str().unwrap_or_default().to_owned();
                let Some(account) = f.subs.iter().find(|s| s.endpoint == endpoint).map(|s| s.account.clone()) else {
                    return StatusCode::NOT_FOUND;
                };
                if f.refuse || !(f.routed.contains(&account) && f.published.contains(&account)) {
                    return StatusCode::FORBIDDEN;
                }
                let body = base64::engine::general_purpose::STANDARD.decode(b["body"].as_str().unwrap()).unwrap();
                f.relayed.push((endpoint, body));
                StatusCode::OK
            }),
        )
        .with_state(fake);
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.set_nonblocking(true).unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async move {
            let l = tokio::net::TcpListener::from_std(l).unwrap();
            axum::serve(l, app).await.unwrap();
        });
    });
    url
}

fn device(account: &str) -> (DeviceKeys, Cert) {
    let keys = DeviceKeys::generate();
    let mut cert = Cert::new(&keys, account, Kind::Browser, "x");
    cert.sign_with(&keys);
    (keys, cert)
}

/// A person with an account on the test's control, and a phone.
struct Person {
    account: &'static str,
    name: &'static str,
    keys: DeviceKeys,
    root: Cert,
    phone: p256::SecretKey,
}

impl Person {
    fn new(account: &'static str, name: &'static str, n: u8) -> Self {
        let (keys, root) = device(account);
        Self { account, name, keys, root, phone: p256::SecretKey::from_slice(&[n; 32]).unwrap() }
    }

    fn endpoint(&self) -> String {
        format!("https://push.test/{}", self.account)
    }

    fn sub(&self) -> PushSub {
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let mut s = PushSub {
            v: 1,
            account: self.account.into(),
            device: String::new(),
            endpoint: self.endpoint(),
            p256dh: b64.encode(self.phone.public_key().to_sec1_bytes()),
            auth: b64.encode([7u8; 16]),
            at: arugula_e2e::now_ms(),
            sig: String::new(),
        };
        s.sign_with(&self.keys);
        s
    }

    fn member(&self, role: TeamRole) -> Member {
        Member { account: self.account.into(), root: self.root.device.clone(), role, name: self.name.into() }
    }

    /// What their phone got, through control.
    fn got(&self, fake: &Shared) -> Vec<Value> {
        let f = fake.lock().unwrap();
        f.relayed
            .iter()
            .filter(|(e, _)| *e == self.endpoint())
            .map(|(_, b)| open_push(&self.phone, &[7u8; 16], b))
            .collect()
    }
}

/// Alex (account `a1`) owns the machine; Bea, Cy and Dee are in Alex's
/// team `t1` (Bea and Dee with phones); `t2` claims Alex founded it, but
/// someone else signed its roster.
struct World {
    fake: Shared,
    url: String,
    #[cfg_attr(not(feature = "labs"), allow(dead_code))]
    alex: DeviceKeys,
    alex_root: Cert,
    daemon: DeviceKeys,
    daemon_cert: Cert,
    bea: Person,
    cy: Person,
    dee: Person,
    t1: (Vec<Roster>, AccountCerts),
}

fn world() -> World {
    world_where(TeamRole::Viewer)
}

/// [`world`], with Dee in `t1` as `dee`.
fn world_where(dee_role: TeamRole) -> World {
    let (alex, alex_root) = device("a1");
    let daemon = DeviceKeys::generate();
    let mut daemon_cert = Cert::new(&daemon, "a1", Kind::Daemon, "box");
    daemon_cert.sign_with(&alex);
    let (bea, cy, dee) = (Person::new("b1", "bea", 7), Person::new("c1", "cy", 8), Person::new("d1", "dee", 9));
    let owner =
        Member { account: "a1".into(), root: alex_root.device.clone(), role: TeamRole::Owner, name: "alex".into() };
    let mut roster = Roster {
        v: 1,
        team: "t1".into(),
        name: "Acme".into(),
        version: 1,
        at: 1,
        members: vec![owner.clone(), bea.member(TeamRole::Editor), cy.member(TeamRole::Viewer), dee.member(dee_role)],
        spent: vec![],
        redeem: None,
        by: String::new(),
        sig: String::new(),
    };
    roster.sign_with(&alex);
    let mut certs: AccountCerts = AccountCerts::new();
    certs.insert("a1".into(), (vec![alex_root.clone()], vec![]));
    for p in [&bea, &cy, &dee] {
        certs.insert(p.account.into(), (vec![p.root.clone()], vec![]));
    }
    let (mallory, _) = device("m1");
    let mut forged = roster.clone();
    forged.team = "t2".into();
    forged.sign_with(&mallory);

    let fake: Shared = Arc::new(Mutex::new(Fake {
        own: vec![alex_root.clone(), daemon_cert.clone()],
        subs: vec![bea.sub(), dee.sub()],
        ..Default::default()
    }));
    {
        let mut f = fake.lock().unwrap();
        f.people.insert("a1".into(), ("alex".into(), alex_root.clone()));
        for p in [&bea, &cy, &dee] {
            f.people.insert(p.account.into(), (p.name.into(), p.root.clone()));
        }
        f.teams.insert("t1".into(), (vec![roster.clone()], certs.clone()));
        f.teams.insert("t2".into(), (vec![forged], certs.clone()));
    }
    let url = serve(fake.clone());
    World { fake, url, alex, alex_root, daemon, daemon_cert, bea, cy, dee, t1: (vec![roster], certs) }
}

impl World {
    /// `t1`'s pin, as Alex's browser holds it.
    fn pin(&self) -> String {
        format!("a1.{}", self.alex_root.device)
    }

    /// A daemon joined to Alex's account (or, with `team`, to `t1`).
    fn daemon(&self, team: bool) -> Daemon {
        let saved = json!({
            "url": self.url,
            "trust": { "account": "a1", "root": self.alex_root.device },
            "cert": self.daemon_cert,
            "certs": [self.alex_root],
            "revocations": [],
            "team": team.then(|| TeamPin { team: "t1".into(), founder: "a1".into(), founder_root: self.alex_root.device.clone() }),
        });
        Daemon::child_in(&[], &[], |state| {
            std::fs::write(state.join("control.json"), saved.to_string()).unwrap();
            self.daemon.save(&state.join("daemon.key")).unwrap();
        })
    }

    fn route(&self, who: &Person) {
        self.fake.lock().unwrap().routed.insert(who.account.into());
    }
}

/// Invite, once the daemon has had its first look at control (until then
/// nobody is known: a 404 changes nothing).
fn invite_when_known(d: &Daemon, body: Value) -> (u16, Value) {
    let mut out = invite(d, body.clone());
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while out.0 == 404 && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
        out = invite(d, body.clone());
    }
    out
}

/// Something that makes the daemon refresh soon (a grant).
fn poke(d: &Daemon, session: u64) {
    share(d, session, "nobody@example.com", "viewer");
}

#[test]
fn team_pins_make_members_nameable_and_delivery_is_what_control_did() {
    let w = world();
    let d = w.daemon(false);
    let (pane, session) = first(&d);
    // Not before a pin: control's word isn't enough.
    std::thread::sleep(Duration::from_millis(500));
    let (status, r) = invite(&d, json!({ "session": session, "who": "bea" }));
    assert_eq!(status, 404, "{r}");

    // A pin whose roster doesn't check out: still nobody.
    let r = d.post("/api/team-pins", json!({ "pins": { "t2": w.pin() } }));
    assert_eq!(r["checked"], json!([]), "{r}");
    let (status, _) = invite(&d, json!({ "session": session, "who": "bea" }));
    assert_eq!(status, 404);

    // Alex's browser pins t1: its members are known, with no grant to t1.
    let r = d.post("/api/team-pins", json!({ "pins": { "t1": w.pin() } }));
    assert_eq!(r["checked"], json!(["t1"]), "{r}");
    assert!(d.get("/api/acl")["grants"].as_array().unwrap().is_empty());

    // Bea is a teammate (control routes her) with a phone: sent, within
    // one refresh, to her alone.
    w.route(&w.bea);
    w.route(&w.dee);
    let (status, r) = invite(&d, json!({ "session": session, "who": "bea", "note": "the flaky test" }));
    assert_eq!(status, 200, "{r}");
    assert_eq!((r["delivery"].as_str(), r["grant"]["principal"].as_str()), (Some("sent"), Some("account:b1")), "{r}");
    let grant = d.get("/api/acl")["grants"][0].clone();
    assert_eq!(grant["root"], w.bea.root.device, "the root the roster names");
    let got = w.bea.got(&w.fake);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(
        (got[0]["tag"].clone(), got[0]["pane"].as_u64()),
        (json!(format!("invite-{}", r["invite"].as_str().unwrap())), Some(pane))
    );
    assert_eq!(got[0]["body"], "the flaky test");
    assert!(w.dee.got(&w.fake).is_empty(), "nobody else");

    // Dee is reachable, with notifications off: unreachable.
    w.fake.lock().unwrap().subs.retain(|s| s.account != "d1");
    let (status, r) = invite(&d, json!({ "session": session, "who": "account:d1" }));
    assert_eq!(status, 200, "{r}");
    assert_eq!(
        (r["delivery"].as_str(), r["reason"].as_str()),
        (Some("unreachable"), Some("they haven't turned on notifications"))
    );

    // Cy isn't routed yet (hasn't accepted): pending, and it goes out after
    // a later refresh that finds him reachable.
    let (status, r) = invite(&d, json!({ "session": session, "who": "cy" }));
    assert_eq!(status, 200, "{r}");
    assert_eq!(r["delivery"], "pending", "{r}");
    assert!(r["reason"].as_str().unwrap().contains("accepted"), "{r}");
    assert!(w.cy.got(&w.fake).is_empty());
    w.fake.lock().unwrap().subs.push(w.cy.sub());
    w.route(&w.cy);
    poke(&d, session);
    d.wait_for("the waiting invite", || w.cy.got(&w.fake).len() == 1);
    assert!(w.cy.got(&w.fake)[0]["tag"].as_str().unwrap().starts_with("invite-"));

    // Control refuses the relay: pending, never sent.
    w.fake.lock().unwrap().refuse = true;
    let (status, r) = invite(&d, json!({ "session": session, "who": "bea", "role": "editor" }));
    assert_eq!(status, 200, "{r}");
    assert_eq!((r["delivery"].as_str(), r["grant"]["granted"].as_bool()), (Some("pending"), Some(true)), "{r}");
    assert_eq!(w.bea.got(&w.fake).len(), 1);
    w.fake.lock().unwrap().refuse = false;
    poke(&d, session);
    d.wait_for("the refused invite, again", || w.bea.got(&w.fake).len() == 2);
    // Once out, it isn't sent again.
    poke(&d, session);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(w.bea.got(&w.fake).len(), 2);
}

/// On a team daemon its members watch the sessions in the team's projects
/// (Arugula #1162): a viewer's invite is only the push, and an editor's
/// shares the session, after which no one's trust is needed to steer it.
#[test]
fn on_a_team_daemon_a_members_role_is_enough_to_watch() {
    let w = world();
    w.fake.lock().unwrap().team = Some(w.t1.clone());
    w.route(&w.bea);
    let d = w.daemon(true);
    let (_, session) = first(&d);
    d.in_team_project(session, "t1");

    // Bea watches it already: no grant, just the push.
    let (status, r) = invite_when_known(&d, json!({ "session": session, "who": "bea", "role": "viewer" }));
    assert_eq!(status, 200, "{r}");
    assert_eq!(r["grant"]["granted"], false, "{r}");
    assert_eq!(r["delivery"], "sent", "{r}");
    assert!(d.get("/api/acl")["grants"].as_array().unwrap().is_empty());
    assert_eq!(w.bea.got(&w.fake).len(), 1);
    // To steer it she's shared it as an editor: a team's machine needs no
    // one's trust then.
    let (status, r) = invite(&d, json!({ "session": session, "who": "bea", "role": "editor", "drive_minutes": 30 }));
    assert_eq!(status, 200, "{r}");
    assert_eq!((r["grant"]["granted"].as_bool(), r["grant"]["role"].as_str()), (Some(true), Some("editor")), "{r}");
    assert_eq!(r["drive"], false, "a team's machine: no one's trust needed");
    let panes = d.get("/api/panes");
    assert!(panes[0]["trusted"].as_array().is_none_or(|t| t.is_empty()), "{panes}");
    // The owner is the owner already.
    let (status, _) = invite(&d, json!({ "session": session, "who": "account:a1" }));
    assert_eq!(status, 404, "this account is never named");
}

/// #386: on a team daemon, the team's other owners get in as the owner,
/// yet each is someone to invite: no grant, just their phone,
/// opening at the pane.
#[cfg(feature = "labs")]
#[test]
fn a_teams_other_owner_is_told_not_granted() {
    let w = world_where(TeamRole::Owner);
    w.fake.lock().unwrap().team = Some(w.t1.clone());
    // The team's box: its team's other owners own it (Arugula #1180).
    w.fake.lock().unwrap().team_box = true;
    w.route(&w.bea);
    w.route(&w.dee);
    let d = w.daemon(true);
    let (pane, session) = first(&d);

    let (status, r) =
        invite_when_known(&d, json!({ "session": session, "who": "dee", "role": "editor", "drive_minutes": 30 }));
    assert_eq!(status, 200, "{r}");
    let grant = &r["grant"];
    assert_eq!((grant["principal"].as_str(), grant["granted"].as_bool()), (Some("account:d1"), Some(false)), "{r}");
    assert_eq!((grant["role"].as_str(), r["drive"].as_bool()), (Some("owner"), None), "{r}");
    assert_eq!(r["delivery"], "sent", "{r}");
    assert!(d.get("/api/acl")["grants"].as_array().unwrap().is_empty());
    let got = w.dee.got(&w.fake);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0]["pane"].as_u64(), Some(pane));
    assert!(w.bea.got(&w.fake).is_empty(), "nobody else");
}

/// #234, end to end: Claude Code in a terminal pane on Alex's own machine
/// (`arugula mcp` with that pane's `$ARUGULA_PANE`) asks to bring Bea,
/// a teammate with no access yet, into the session. Nothing is shared
/// until Alex sends the card; then, through control, Bea's phone gets
/// exactly one invite, opening at the pane, and the agent reads `sent`.
#[test]
fn an_agent_in_a_terminal_asks_and_the_owner_sends() {
    let w = world();
    let d = w.daemon(false);
    let (pane, session) = first(&d);
    let r = d.post("/api/team-pins", json!({ "pins": { "t1": w.pin() } }));
    assert_eq!(r["checked"], json!(["t1"]), "{r}");
    w.route(&w.bea);

    let m = Mcp::bridge(&d, Some(pane));
    let r = m.call("invite_person", json!({ "who": "bea", "note": "the flaky test needs your eyes" })).unwrap();
    assert_eq!((r["status"].as_str(), r["who"].as_str()), (Some("waiting"), Some("account:b1")), "{r}");
    let (draft, block) = (r["draft"].as_str().unwrap().to_owned(), r["block"].as_u64().unwrap());
    assert!(d.get("/api/acl")["grants"].as_array().unwrap().is_empty(), "nothing shared yet");
    std::thread::sleep(Duration::from_millis(500));
    assert!(w.bea.got(&w.fake).is_empty());

    // Alex sends it from the card (here, as the swarm's rail would).
    let card = d.get("/api/panes").as_array().unwrap().iter().find(|p| p["id"] == block).unwrap()["ask"].clone();
    assert_eq!(card["source"], "invite", "{card}");
    let act = json!({ "action": "answer", "pane": block, "id": card["id"], "content": { "role": "viewer" } });
    let r = d.post("/api/attention/act", act);
    assert_eq!(r["results"][0]["ok"], true, "{r}");
    let sent = std::time::Instant::now();
    while w.bea.got(&w.fake).is_empty() {
        assert!(sent.elapsed() < Duration::from_secs(10), "Bea's phone heard nothing in 10s");
        std::thread::sleep(Duration::from_millis(50));
    }
    let got = w.bea.got(&w.fake);
    assert!(got[0]["tag"].as_str().unwrap().starts_with("invite-"), "{got:?}");
    assert_eq!(got[0]["pane"].as_u64(), Some(pane));
    assert_eq!(got[0]["session"].as_u64(), Some(session));
    assert_eq!(got[0]["body"], "the flaky test needs your eyes");

    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let r = loop {
        let r = m.call("read_invite", json!({ "draft": draft })).unwrap();
        if r["status"] != "waiting" {
            break r;
        }
        assert!(std::time::Instant::now() < deadline, "{r}");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!((r["status"].as_str(), r["delivery"].as_str()), (Some("sent"), Some("sent")), "{r}");
    assert_eq!(d.get("/api/acl")["grants"][0]["principal"], "account:b1");
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(w.bea.got(&w.fake).len(), 1, "exactly one");
}

#[cfg(feature = "labs")]
type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

#[cfg(feature = "labs")]
/// A device's channel to the daemon at `/e2e`, as control's relay hands it
/// over, once the daemon lets that device in (it has to have fetched the
/// team's certificates first).
async fn channel(d: &Daemon, daemon: &DeviceKeys, keys: &DeviceKeys) -> (Ws, Channel) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{}/e2e", d.port)).await.unwrap();
        let (init, m1) = Initiator::start(keys, &daemon.noise_public, &prologue(&daemon.id())).unwrap();
        ws.send(Message::Binary(m1.into())).await.unwrap();
        if let Some(Ok(Message::Binary(m2))) = ws.next().await
            && let Ok((said, ch)) = init.finish(&m2)
            && Refusal::decode(&said).is_none()
        {
            return (ws, ch);
        }
        assert!(std::time::Instant::now() < deadline, "the daemon never let that device in");
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// A POST through the channel: its status and JSON body.
#[cfg(feature = "labs")]
async fn channel_post(ws: &mut Ws, ch: &Channel, path: &str, body: Value) -> (u16, Value) {
    channel_call(ws, ch, "POST", path, body).await
}

#[cfg(feature = "labs")]
async fn channel_call(ws: &mut Ws, ch: &Channel, method: &str, path: &str, body: Value) -> (u16, Value) {
    let head = RequestHead {
        method: method.into(),
        path: path.into(),
        content_type: Some("application/json".into()),
        stream: false,
        headers: Default::default(),
    };
    for w in ch.seal(&Msg::Request { id: 1, head, body: body.to_string().into_bytes() }).unwrap() {
        ws.send(Message::Binary(w.into())).await.unwrap();
    }
    loop {
        let m = tokio::time::timeout(Duration::from_secs(10), ws.next()).await.expect("an answer");
        let Some(Ok(Message::Binary(w))) = m else { panic!("the channel closed") };
        if let Some(Msg::Response { head, body, .. }) = ch.open(&w).unwrap() {
            return (head.status, serde_json::from_slice(&body).unwrap_or(Value::Null));
        }
    }
}

/// #1066: a Doc's link belongs to the account that shares it. A team's other
/// owner has the owner's rights here, but sharing, reading the link's key
/// back and unsharing are refused them (the M79 rule), by the block's
/// methods and by the account list's routes; the machine's own account,
/// through the same kind of channel, is not.
#[cfg(feature = "labs")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_teams_other_owner_cant_share_a_doc_or_read_its_link() {
    let w = world_where(TeamRole::Owner);
    w.fake.lock().unwrap().team = Some(w.t1.clone());
    let d = w.daemon(true);
    arugula_testkit::labs(&d.state, true);
    let (pane, _) = first(&d);
    let doc = d.post("/api/blocks", json!({ "type": "doc", "config": { "title": "Plan" }, "split": pane, "local": true }))
        ["block"]
        .as_u64()
        .unwrap();
    let (mut dee, dee_ch) = channel(&d, &w.daemon, &w.dee.keys).await;
    let (mut alex, alex_ch) = channel(&d, &w.daemon, &w.alex).await;
    let id = "0123456789abcdef0123456789abcdef";

    let mut calls = Vec::new();
    for m in ["doc_share", "doc_share_update", "doc_unshare", "doc_shares"] {
        calls.push(("POST", format!("/api/blocks/{doc}/call/{m}")));
    }
    calls.push(("GET", format!("/api/doc-links/{id}")));
    calls.push(("DELETE", format!("/api/doc-links/{id}")));
    // Deleting a Doc from the library (#1493) is the same account's.
    calls.push(("DELETE", format!("/api/docs/{}", &id[..16])));
    // ...and so is sharing one by its id, with no block (Arugula #819).
    calls.push(("POST", format!("/api/docs/{}/share", &id[..16])));
    for (method, path) in &calls {
        let (status, r) = channel_call(&mut dee, &dee_ch, method, path, json!({})).await;
        assert_eq!(status, 403, "dee {method} {path}: {r}");
        // Alex's own account is past the refusal (this machine hasn't joined
        // control, or never shared that: something else says no).
        let (status, r) = channel_call(&mut alex, &alex_ch, method, path, json!({})).await;
        assert_ne!(status, 403, "alex {method} {path}: {r}");
    }
}

/// #1796: an agent's invite is this machine's own account's. A team's other
/// owner is `owner` to the mux, but its card, read or answered by `call` or
/// the act route, is refused them, and the card stays; the machine's own
/// account, through the same kind of channel, reads it and declines it.
#[cfg(feature = "labs")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_teams_other_owner_cant_answer_or_read_an_agents_invite() {
    let w = world_where(TeamRole::Owner);
    w.fake.lock().unwrap().team = Some(w.t1.clone());
    w.fake.lock().unwrap().team_box = true;
    let d = w.daemon(true);
    let (pane, _) = first(&d);
    w.route(&w.bea);
    let r = std::thread::scope(|t| {
        t.spawn(|| Mcp::bridge(&d, Some(pane)).call("invite_person", json!({ "who": "bea", "note": "the flaky test" })))
            .join()
            .unwrap()
    })
    .unwrap();
    let block = r["block"].as_u64().unwrap();
    let card =
        || d.get("/api/panes").as_array().unwrap().iter().find(|p| p["id"] == block).map(|p| p["ask"].clone()).unwrap();
    d.wait_for("the card", || !card().is_null());
    let id = card()["id"].clone();

    let (mut dee, dee_ch) = channel(&d, &w.daemon, &w.dee.keys).await;
    let (mut alex, alex_ch) = channel(&d, &w.daemon, &w.alex).await;
    let only = "only the session's owner sends or declines an invite";
    let act = json!({ "action": "answer", "pane": block, "id": id, "content": { "role": "viewer" } });
    let (status, r) = channel_post(&mut dee, &dee_ch, "/api/attention/act", act).await;
    assert_eq!(status, 403, "act: {r}");
    assert!(r.to_string().contains(only), "act: {r}");
    for method in ["state", "drafts", "answer", "decline"] {
        let path = format!("/api/blocks/{block}/call/{method}");
        let (status, r) = channel_post(&mut dee, &dee_ch, &path, json!({ "id": id })).await;
        assert_eq!(status, 403, "{method}: {r}");
        assert!(r.to_string().contains(only), "{method}: {r}");
    }
    assert_eq!(card()["id"], id, "the card is still there");
    assert!(w.bea.got(&w.fake).is_empty(), "nothing was sent");

    for method in ["state", "drafts"] {
        let path = format!("/api/blocks/{block}/call/{method}");
        let (status, r) = channel_post(&mut alex, &alex_ch, &path, json!({})).await;
        assert_eq!(status, 200, "alex {method}: {r}");
    }
    let path = format!("/api/blocks/{block}/call/decline");
    let (status, r) = channel_post(&mut alex, &alex_ch, &path, json!({ "id": id })).await;
    assert_eq!(status, 200, "alex declines: {r}");
}

/// A Doc in this machine's library, as one made before it joined a team
/// leaves it: `doc new` on a team's machine makes the team's (Arugula #862).
#[cfg(feature = "labs")]
fn a_library_doc(state: &std::path::Path, title: &str) -> String {
    let id = "0123456789abcdef";
    let dir = state.join("docs").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    let meta = json!({ "id": id, "title": title, "made": 1, "updated": 1, "by": "alex" });
    std::fs::write(dir.join("meta.json"), meta.to_string()).unwrap();
    id.to_owned()
}

/// #1067: the card an agent's `doc share` raises is the owner's to answer, and
/// a team's other owner is `owner` to the mux, so only the routes' own check
/// stops them: both the act route and `call answer` say 403, the card stays,
/// and nothing is shared (a Share that got through would settle the ask and
/// take the card down, one way or the other).
#[cfg(feature = "labs")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_teams_other_owner_cant_answer_a_docs_share_card() {
    let w = world_where(TeamRole::Owner);
    w.fake.lock().unwrap().team = Some(w.t1.clone());
    // The team's box: its team's other owners own it (Arugula #1180).
    w.fake.lock().unwrap().team_box = true;
    let d = w.daemon(true);
    arugula_testkit::labs(&d.state, true);
    let (pane, _) = first(&d);
    // The MCP bridge runs a runtime of its own: off this one's threads.
    let via_mcp = |args: Value| -> Value {
        std::thread::scope(|t| t.spawn(|| Mcp::bridge(&d, Some(pane)).call("doc", args).unwrap()).join().unwrap())
    };
    let id = a_library_doc(&d.state, "Plan");
    let doc = via_mcp(json!({ "kind": "open", "doc": id }))["block"].as_u64().unwrap();
    let r = via_mcp(json!({ "kind": "share", "block": doc }));
    assert_eq!(r["status"], "waiting", "{r}");
    let card =
        || d.get("/api/panes").as_array().unwrap().iter().find(|p| p["id"] == doc).map(|p| p["ask"].clone()).unwrap();
    d.wait_for("the card", || !card().is_null());
    let id = card()["id"].clone();

    let (mut dee, dee_ch) = channel(&d, &w.daemon, &w.dee.keys).await;
    let only = "only the owner can share this Doc";
    let act = json!({ "action": "answer", "pane": doc, "id": id, "content": {} });
    let (status, r) = channel_post(&mut dee, &dee_ch, "/api/attention/act", act).await;
    assert_eq!(status, 403, "act: {r}");
    assert!(r.to_string().contains(only), "act: {r}");
    for method in ["answer", "decline"] {
        let (status, r) =
            channel_post(&mut dee, &dee_ch, &format!("/api/blocks/{doc}/call/{method}"), json!({ "id": id })).await;
        assert_eq!(status, 403, "{method}: {r}");
        assert!(r.to_string().contains(only), "{method}: {r}");
    }

    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(card()["id"], id, "the card is still there");
    assert!(d.state(doc)["shared"].is_null());
    assert!(!d.state.join("doc-links.json").exists(), "nothing was shared");
    let r = via_mcp(json!({ "kind": "share", "block": doc }));
    assert_eq!(r["status"], "waiting", "still pending: {r}");
}

/// An open channel is as whoever its device is now: a team owner made a
/// viewer while theirs is open has it closed (their client opens a new one,
/// as a viewer), and a follow it was streaming stops with it rather than
/// going on through the socket.
#[cfg(feature = "labs")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_channel_closes_when_its_owner_is_made_a_viewer_and_its_follow_stops() {
    let w = world_where(TeamRole::Owner);
    w.fake.lock().unwrap().team = Some(w.t1.clone());
    // The team's box: its team's other owners own it (Arugula #1180).
    w.fake.lock().unwrap().team_box = true;
    let d = w.daemon(true);
    let (_, session) = first(&d);
    let ticker =
        d.post("/api/run", json!({ "command": "while :; do echo tick; sleep 0.2; done" }))["pane"].as_u64().unwrap();
    let (mut dee, ch) = channel(&d, &w.daemon, &w.dee.keys).await;

    // Dee follows the pane through the channel.
    let head = RequestHead {
        method: "GET".into(),
        path: format!("/api/panes/{ticker}/tail?follow=1"),
        content_type: None,
        stream: true,
        headers: Default::default(),
    };
    for m in ch.seal(&Msg::Request { id: 7, head, body: vec![] }).unwrap() {
        dee.send(Message::Binary(m.into())).await.unwrap();
    }
    // What the follow streams, until the socket ends or `secs` pass:
    // whether it ended.
    async fn follow(ws: &mut Ws, ch: &Channel, secs: u64, mut seen: impl FnMut(&[u8]) -> bool) -> bool {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
        loop {
            match tokio::time::timeout_at(deadline, ws.next()).await {
                Err(_) => return false,
                Ok(None | Some(Err(_)) | Some(Ok(Message::Close(_)))) => return true,
                Ok(Some(Ok(Message::Binary(w)))) => {
                    if let Ok(Some(Msg::Response { id: 7, body, .. })) = ch.open(&w)
                        && seen(&body)
                    {
                        return false;
                    }
                }
                Ok(Some(Ok(_))) => {}
            }
        }
    }
    let mut ticks = 0;
    let ended = follow(&mut dee, &ch, 15, |b| {
        ticks += String::from_utf8_lossy(b).matches("tick").count();
        ticks >= 3
    })
    .await;
    assert!(!ended && ticks >= 3, "the follow streams ({ticks} ticks)");

    // Alex makes Dee a viewer.
    {
        let (mut rosters, certs) = w.t1.clone();
        let mut next = rosters[0].clone();
        next.version = 2;
        next.at = 2;
        next.members.iter_mut().find(|m| m.account == w.dee.account).unwrap().role = TeamRole::Viewer;
        next.sign_with(&w.alex);
        rosters.push(next);
        w.fake.lock().unwrap().team = Some((rosters, certs));
    }
    poke(&d, session);
    let ended = follow(&mut dee, &ch, 20, |_| false).await;
    assert!(ended, "the channel stayed open, still following, after Dee was made a viewer");
}

/// Remote input off (aru-141) holds for another person's device too: a
/// team's roster, and so whose devices it lets in, is control's word now
/// (#1005). A team owner's device channel that could type closes when it
/// goes off, and a new one only watches; the machine's own account's
/// devices type as before.
#[cfg(feature = "labs")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_input_off_makes_a_team_owners_device_a_viewer() {
    let w = world_where(TeamRole::Owner);
    w.fake.lock().unwrap().team = Some(w.t1.clone());
    // The team's box: its team's other owners own it (Arugula #1180).
    w.fake.lock().unwrap().team_box = true;
    let d = w.daemon(true);
    let (pane, session) = first(&d);
    // With remote input off, Dee watches as the team does: the sessions in
    // its projects (Arugula #1162).
    d.in_team_project(session, "t1");
    let send = format!("/api/panes/{pane}/send");
    let typed = || json!({ "text": "echo hi" });
    let (mut dee, dee_ch) = channel(&d, &w.daemon, &w.dee.keys).await;
    let (status, r) = channel_post(&mut dee, &dee_ch, &send, typed()).await;
    assert_eq!(status, 200, "a team owner types with remote input on: {r}");

    std::fs::write(d.state.join("sharing.json"), r#"{ "remote_input": false }"#).unwrap();
    let closed = tokio::time::timeout(Duration::from_secs(8), async {
        while let Some(Ok(m)) = dee.next().await {
            if matches!(m, Message::Close(_)) {
                break;
            }
        }
    })
    .await;
    assert!(closed.is_ok(), "a team owner's device channel stayed open with remote input off");
    let (mut dee, dee_ch) = channel(&d, &w.daemon, &w.dee.keys).await;
    let (status, r) = channel_post(&mut dee, &dee_ch, &send, typed()).await;
    assert_eq!(status, 403, "a team owner's device typed with remote input off: {r}");
    let (status, r) = channel_call(&mut dee, &dee_ch, "GET", &format!("/api/panes/{pane}/capture"), json!({})).await;
    assert_eq!(status, 200, "a team owner watches with remote input off: {r}");
    // The machine's own account's device is its owner still.
    let (mut alex, alex_ch) = channel(&d, &w.daemon, &w.alex).await;
    let (status, r) = channel_post(&mut alex, &alex_ch, &send, typed()).await;
    assert_eq!(status, 200, "the account's own device: {r}");
}
